//! Keeping the documents of accounts, and telling an author's devices when one changes.

use std::{
	collections::HashMap,
	convert::Infallible,
	str::FromStr,
	sync::{Arc, Mutex},
	time::Duration,
};

use axum::{
	Json, Router,
	body::Bytes,
	extract::{DefaultBodyLimit, Path, Query, State},
	http::{HeaderMap, StatusCode, header},
	response::{
		IntoResponse, Response, Sse,
		sse::{Event, KeepAlive},
	},
	routing::get,
};
use axum_extra::extract::CookieJar;
use futures_util::{Stream, StreamExt as _, stream};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use webauthn_rs::prelude::Uuid;

use crate::{
	accounts::{Accounts, Refused, locked},
	desks::{self, Desks, News, Presence},
};

/// The most a compressed document can take.
const LARGEST: usize = 32 * 1024 * 1024;
/// More often than anything between here and the browser gives up on a quiet connection.
const KEEP_ALIVE: Duration = Duration::from_secs(25);
/// How many changes a listener can fall behind by before it's told to start over.
const BACKLOG: usize = 64;

/// Which tab uploads a document, and how many changes had been made to it there.
const TAB: &str = "x-ashling-tab";
const AT: &str = "x-ashling-at";

const GONE: Refused = Refused(
	StatusCode::NOT_FOUND,
	"That document isn't in your account.",
);

fn said<T: FromStr>(headers: &HeaderMap, name: &str) -> Option<T> {
	headers.get(name)?.to_str().ok()?.parse().ok()
}

#[derive(Serialize)]
struct Kept {
	version: String,
}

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

pub(crate) struct Shelf {
	versions: tokio::sync::Mutex<Option<HashMap<Uuid, String>>>,
	/// Nothing once the server is stopping.
	news: Mutex<Option<broadcast::Sender<News>>>,
	pub(crate) desks: Mutex<Desks>,
}

impl Shelves {
	pub(crate) fn of(&self, account: Uuid) -> Arc<Shelf> {
		locked(&self.0)
			.entry(account)
			.or_insert_with(|| {
				Arc::new(Shelf {
					versions: tokio::sync::Mutex::default(),
					news: Mutex::new(Some(broadcast::channel(BACKLOG).0)),
					desks: Mutex::default(),
				})
			})
			.clone()
	}

	pub(crate) fn close(&self) {
		for shelf in locked(&self.0).values() {
			locked(&shelf.news).take();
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

	pub(crate) async fn kept(&self, id: Uuid, version: String, from: Option<(Uuid, u64)>) {
		if let Some(versions) = &mut *self.versions.lock().await {
			versions.insert(id, version.clone());
		}
		locked(&self.desks).kept(id, &version, from);
		self.tell(News::Kept { id, version });
	}

	pub(crate) fn tell(&self, news: News) {
		if let Some(all) = &*locked(&self.news) {
			// It only fails when nobody is listening.
			let _ = all.send(news);
		}
	}
}

pub(crate) fn routes() -> Router<Accounts> {
	Router::new()
		.route("/documents", get(list))
		.route("/documents/changes", get(listen))
		.route("/documents/{id}", get(fetch).put(keep))
		.merge(desks::routes())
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
	let from = said(&headers, TAB).zip(said(&headers, AT));
	shelf.kept(id, version.clone(), from).await;
	Ok(Json(Kept { version }).into_response())
}

#[derive(Deserialize)]
struct Listening {
	/// Which tab is listening.
	tab: Option<Uuid>,
}

/// Tells the browser of each change from now on. It's for the browser to first ask for the list.
// spec: SYN#fetching
async fn listen(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Query(Listening { tab }): Query<Listening>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let news = locked(&shelf.news)
		.as_ref()
		.map(broadcast::Sender::subscribe)
		.ok_or(Refused(
			StatusCode::SERVICE_UNAVAILABLE,
			"The server is stopping.",
		))?;
	let presence = Presence::new(shelf, tab);
	let news = BroadcastStream::new(news)
		// The browser starts over when this ends, and so misses nothing.
		.take_while(|news| std::future::ready(news.is_ok()))
		.filter_map(async |news| news.ok()?.event().ok());
	// Something to send at once, so that the browser knows it's listening.
	let ready = Event::default().event("ready").json_data(presence.ready());
	let ready = stream::iter(ready);
	let events = ready.chain(news).map(move |event| {
		// Lasts as long as the browser listens.
		let _present = &presence;
		Ok(event)
	});
	Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)))
}
