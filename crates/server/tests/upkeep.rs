use std::{
	io::{Read, Write},
	sync::Arc,
};

use ashling_server::{Accounts, Helpers};
use axum::{
	body::Body,
	http::{Request, StatusCode},
};
use chrono::{DateTime, TimeDelta, Utc};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use futures_util::TryStreamExt;
use object_store::{ObjectStore, ObjectStoreExt, memory::InMemory, path::Path};
use serde_json::{Value, json};
use tower::ServiceExt;
use webauthn_rs::prelude::{Url, Uuid};

const ACCOUNT: &str = "11111111-1111-4111-8111-111111111111";
const DOCUMENT: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

struct Server {
	store: Arc<InMemory>,
	accounts: Accounts,
	began: DateTime<Utc>,
}

impl Server {
	fn new() -> Self {
		let store = Arc::new(InMemory::new());
		let origin = Url::parse("https://ashling.example.com").expect("address");
		let accounts = Accounts::new(store.clone(), origin).expect("accounts");
		Self {
			store,
			accounts,
			began: Utc::now(),
		}
	}

	async fn keep(&self, contents: Value) {
		let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
		let contents = contents.to_string();
		encoder.write_all(contents.as_bytes()).expect("compressed");
		self.keep_raw(encoder.finish().expect("compressed")).await;
	}

	async fn keep_raw(&self, contents: Vec<u8>) {
		self.store
			.put(&document(), contents.into())
			.await
			.expect("kept");
	}

	async fn read(&self, path: &str) -> Value {
		let found = self.store.get(&Path::from(path)).await.expect(path);
		let bytes = found.bytes().await.expect("contents");
		let mut text = String::new();
		GzDecoder::new(&bytes[..])
			.read_to_string(&mut text)
			.expect("compressed");
		serde_json::from_str(&text).expect("JSON")
	}

	async fn under(&self, folder: &str) -> Vec<String> {
		let folder = Path::from(folder);
		let found: Vec<_> = self
			.store
			.list(Some(&folder))
			.try_collect()
			.await
			.expect("list");
		let mut found: Vec<_> = found.into_iter().map(|o| o.location.to_string()).collect();
		found.sort();
		found
	}

	fn after(&self, days: i64) -> DateTime<Utc> {
		self.began + TimeDelta::days(days)
	}

	async fn upkeep(&self, days: i64) {
		let done = self.accounts.upkeep(self.after(days)).await.expect("done");
		assert_eq!(done.expect("something to do").failed, 0);
	}

	/// Where the backup made after so many days is.
	fn backup(&self, days: i64) -> String {
		let day = self.after(days).date_naive();
		format!("backups/{ACCOUNT}/{DOCUMENT}/{day}")
	}
}

fn document() -> Path {
	Path::from(format!("documents/{ACCOUNT}/{DOCUMENT}"))
}

fn file(title: &str) -> Value {
	json!({ "format": "ashling", "title": title, "version": 1, "document": {} })
}

// spec: UPK#backups
#[tokio::test]
async fn documents_are_backed_up_when_they_change() {
	let server = Server::new();
	server.keep(file("one")).await;
	server.upkeep(0).await;
	server.keep(file("two")).await;
	let again = server.accounts.upkeep(server.after(0)).await;
	assert!(again.expect("done").is_none(), "it's done once a day");
	assert_eq!(server.read(&server.backup(0)).await, file("one"));

	server.upkeep(1).await;
	assert_eq!(server.read(&server.backup(1)).await, file("two"));
	server.upkeep(2).await;
	let both = [server.backup(0), server.backup(1)];
	assert_eq!(server.under("backups").await, both);

	server.upkeep(28).await;
	assert_eq!(server.under("backups").await, both);
	server.upkeep(29).await;
	assert_eq!(server.under("backups").await, [server.backup(1)]);
	server.upkeep(400).await;
	assert_eq!(server.under("backups").await, [server.backup(1)]);
}

// spec: UPK#removal
#[tokio::test]
async fn documents_deleted_long_ago_are_removed() {
	let server = Server::new();
	let mut deleted = file("one");
	deleted["deleted"] = server.began.timestamp_millis().into();
	server.keep(deleted.clone()).await;
	server.upkeep(0).await;
	server.upkeep(30).await;
	let path = document().to_string();
	assert_eq!(server.read(&path).await, deleted);
	server.upkeep(31).await;
	let removed = json!({ "format": "ashling", "removed": true });
	assert_eq!(server.read(&path).await, removed);
}

// spec: UPK#removal
#[tokio::test]
async fn restored_and_unreadable_documents_are_not_removed() {
	let server = Server::new();
	let mut deleted = file("one");
	deleted["deleted"] = server.began.timestamp_millis().into();
	server.keep(deleted).await;
	server.upkeep(0).await;
	server.keep(file("one")).await;
	server.upkeep(40).await;
	let path = document().to_string();
	assert_eq!(server.read(&path).await, file("one"));

	server.keep_raw(b"not compressed".to_vec()).await;
	server.upkeep(80).await;
	let kept = server.store.get(&document()).await.expect("kept");
	assert_eq!(kept.bytes().await.expect("contents"), "not compressed");
}

// spec: UPK#backups
#[tokio::test]
async fn backups_go_within_30_days_of_the_document() {
	for removed in [true, false] {
		let server = Server::new();
		server.keep(file("one")).await;
		server.upkeep(0).await;
		if removed {
			let removed = json!({ "format": "ashling", "removed": true });
			server.keep(removed).await;
		} else {
			server.store.delete(&document()).await.expect("deleted");
		}
		server.upkeep(1).await;
		server.upkeep(27).await;
		assert_eq!(server.under("backups").await, [server.backup(0)]);
		server.upkeep(29).await;
		assert!(server.under("backups").await.is_empty());
	}
}

// spec: UPK#restoring
#[tokio::test]
async fn a_backup_is_restored_as_a_separate_document() {
	let server = Server::new();
	let mut deleted = file("one");
	deleted["deleted"] = server.began.timestamp_millis().into();
	server.keep(deleted).await;
	server.upkeep(0).await;
	server.keep(file("two")).await;
	server.upkeep(3).await;

	let id: Uuid = DOCUMENT.parse().expect("identifier");
	let days = server.accounts.backups(id).await.expect("backups");
	let made = [0, 3].map(|n| server.after(n).date_naive());
	assert_eq!(days, made);
	let before = server.after(-1).date_naive();
	assert!(server.accounts.restore(id, before).await.is_err());

	let between = server.after(2).date_naive();
	let (day, new) = server
		.accounts
		.restore(id, between)
		.await
		.expect("restored");
	assert_eq!(day, made[0]);
	let mut restored = file("one");
	restored["other"] = true.into();
	let path = format!("documents/{ACCOUNT}/{new}");
	assert_eq!(server.read(&path).await, restored);
	assert_eq!(server.read(document().as_ref()).await, file("two"));
}

// spec: UPK#schedule
#[tokio::test]
async fn unfinished_upkeep_is_reported() {
	let server = Server::new();
	let routes = ashling_server::routes(
		std::path::Path::new("nowhere"),
		Some(server.accounts.clone()),
		Helpers::default(),
	);
	let status = async || {
		let request = Request::get("/api/upkeep")
			.body(Body::empty())
			.expect("request");
		routes
			.clone()
			.oneshot(request)
			.await
			.expect("answer")
			.status()
	};
	assert_eq!(status().await, StatusCode::SERVICE_UNAVAILABLE);
	server.upkeep(0).await;
	assert_eq!(status().await, StatusCode::NO_CONTENT);
}
