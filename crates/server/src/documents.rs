//! Keeping the documents of accounts, and telling an author's devices when one changes.

use std::{
	collections::HashMap,
	convert::Infallible,
	sync::{Arc, Mutex, MutexGuard, PoisonError},
	time::Duration,
};

use axum::{
	Json, Router,
	body::Bytes,
	extract::{DefaultBodyLimit, Path, State},
	http::{HeaderMap, StatusCode, header},
	response::{
		IntoResponse, Response, Sse,
		sse::{Event, KeepAlive},
	},
	routing::get,
};
use axum_extra::extract::CookieJar;
use futures_util::{Stream, StreamExt as _, stream};
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use webauthn_rs::prelude::Uuid;

use crate::accounts::{Accounts, Refused};

/// The most a compressed document can take.
const LARGEST: usize = 32 * 1024 * 1024;
/// More often than anything between here and the browser gives up on a quiet connection.
const KEEP_ALIVE: Duration = Duration::from_secs(25);
/// How many changes a listener can fall behind by before it's told to start over.
const BACKLOG: usize = 64;

const GONE: Refused = Refused(
	StatusCode::NOT_FOUND,
	"That document isn't in your account.",
);

#[derive(Serialize)]
struct Listed {
	account: Uuid,
	/// The version of each document.
	documents: HashMap<Uuid, String>,
}

/// What is known of each account's documents while the server runs. Only this server changes them,
/// so it needs to list them in the storage once.
#[derive(Default)]
pub(crate) struct Shelves(Mutex<HashMap<Uuid, Arc<Shelf>>>);

struct Shelf {
	versions: tokio::sync::Mutex<Option<HashMap<Uuid, String>>>,
	/// Nothing once the server is stopping.
	changes: Mutex<Option<broadcast::Sender<Change>>>,
}

#[derive(Debug, Clone, Serialize)]
struct Change {
	id: Uuid,
	version: String,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
	mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shelves {
	fn of(&self, account: Uuid) -> Arc<Shelf> {
		locked(&self.0)
			.entry(account)
			.or_insert_with(|| {
				Arc::new(Shelf {
					versions: tokio::sync::Mutex::default(),
					changes: Mutex::new(Some(broadcast::channel(BACKLOG).0)),
				})
			})
			.clone()
	}

	pub(crate) fn close(&self) {
		for shelf in locked(&self.0).values() {
			locked(&shelf.changes).take();
		}
	}
}

impl Shelf {
	async fn versions(
		&self,
		accounts: &Accounts,
		account: Uuid,
	) -> Result<HashMap<Uuid, String>, Refused> {
		let mut versions = self.versions.lock().await;
		if versions.is_none() {
			*versions = Some(accounts.0.records.documents(account).await?);
		}
		Ok(versions.clone().unwrap_or_default())
	}

	async fn changed(&self, change: Change) {
		if let Some(versions) = &mut *self.versions.lock().await {
			versions.insert(change.id, change.version.clone());
		}
		if let Some(changes) = &*locked(&self.changes) {
			// It only fails when nobody is listening.
			let _ = changes.send(change);
		}
	}
}

pub(crate) fn routes() -> Router<Accounts> {
	Router::new()
		.route("/documents", get(list))
		.route("/documents/changes", get(listen))
		.route("/documents/{id}", get(fetch).put(keep))
		.layer(DefaultBodyLimit::max(LARGEST))
}

async fn list(State(accounts): State<Accounts>, jar: CookieJar) -> Result<Json<Listed>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	Ok(Json(Listed {
		account: session.account,
		documents: shelf.versions(&accounts, session.account).await?,
	}))
}

async fn fetch(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let found = accounts.0.records.document(session.account, id).await?;
	let (version, contents) = found.ok_or(GONE)?;
	// spec: SYN#stored-form
	let headers = [
		(header::CONTENT_TYPE, "application/json".to_owned()),
		(header::CONTENT_ENCODING, "gzip".to_owned()),
		(header::ETAG, version),
	];
	Ok((headers, contents))
}

// spec: SYN#conflicts
async fn keep(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	headers: HeaderMap,
	contents: Bytes,
) -> Result<Response, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let replaces = match (
		headers.get(header::IF_MATCH),
		headers.get(header::IF_NONE_MATCH),
	) {
		(Some(version), None) => Some(version.to_str().unwrap_or_default().to_owned()),
		(None, Some(any)) if any == "*" => None,
		_ => {
			return Err(Refused(
				StatusCode::PRECONDITION_REQUIRED,
				"The version being replaced wasn't given.",
			));
		}
	};
	let shelf = accounts.0.shelves.of(session.account);
	let records = &accounts.0.records;
	let kept = records
		.write_document(session.account, id, replaces, contents)
		.await?;
	let Some(version) = kept else {
		// In case what is known of the account is what's wrong.
		shelf.versions.lock().await.take();
		return Ok(StatusCode::PRECONDITION_FAILED.into_response());
	};
	let change = Change { id, version };
	shelf.changed(change.clone()).await;
	Ok(Json(change).into_response())
}

/// Tells the browser of each change from now on. It's for the browser to first ask for the list.
// spec: SYN#fetching
async fn listen(
	State(accounts): State<Accounts>,
	jar: CookieJar,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let changes = locked(&shelf.changes)
		.as_ref()
		.map(broadcast::Sender::subscribe)
		.ok_or(Refused(
			StatusCode::SERVICE_UNAVAILABLE,
			"The server is stopping.",
		))?;
	let changes = BroadcastStream::new(changes)
		// The browser starts over when this ends, and so misses nothing.
		.take_while(|change| std::future::ready(change.is_ok()))
		.filter_map(async |change| Event::default().json_data(change.ok()?).ok());
	// Something to send at once, so that the browser knows it's listening. Browsers ignore
	// events without data.
	let ready = stream::once(async { Event::default().event("ready").data("listening") });
	Ok(Sse::new(ready.chain(changes).map(Ok)).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)))
}
