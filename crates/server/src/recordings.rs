//! Keeping the recordings of accounts.

use std::collections::HashMap;

use axum::{
	Json, Router,
	body::{Body, Bytes},
	extract::{DefaultBodyLimit, Path, State},
	http::{HeaderMap, StatusCode, header},
	response::IntoResponse,
	routing::{get, put},
};
use axum_extra::extract::CookieJar;
use futures_util::StreamExt as _;
use serde::Serialize;
use serde_json::value::RawValue;
use webauthn_rs::prelude::Uuid;

use crate::{
	accounts::{Accounts, Refused},
	records::Piece,
};

/// The most a recording can take.
const LARGEST: u64 = 1024 * 1024 * 1024;
/// The most what is known of one can take, which is mostly its transcript.
const LARGEST_ABOUT: usize = 4 * 1024 * 1024;
/// How many pieces of a recording can be on their way to the storage. Each takes 5 MB of memory.
const AT_ONCE: usize = 2;

const GONE: Refused = Refused(StatusCode::GONE, "That recording was deleted.");
const MISSING: Refused = Refused(
	StatusCode::NOT_FOUND,
	"That recording isn't in your account.",
);
const TOO_LARGE: Refused = Refused(
	StatusCode::PAYLOAD_TOO_LARGE,
	"That recording is too large to keep. The limit is 1 GB.",
);
const NO_LENGTH: Refused = Refused(StatusCode::LENGTH_REQUIRED, "That recording has no size.");
const CUT_SHORT: Refused = Refused(
	StatusCode::BAD_REQUEST,
	"The recording didn't arrive in full.",
);
const NOT_ABOUT: Refused = Refused(
	StatusCode::BAD_REQUEST,
	"That doesn't describe a recording.",
);

#[derive(Serialize)]
struct Listed {
	account: Uuid,
	/// The version of what is known of each, or nothing if it was deleted.
	recordings: HashMap<Uuid, Option<String>>,
}

#[derive(Serialize)]
struct Kept {
	version: String,
}

// spec: DIC#recordings-in-an-account
pub(crate) fn routes() -> Router<Accounts> {
	Router::new()
		.route("/recordings", get(list))
		.route("/recordings/{id}", get(about).put(describe).delete(remove))
		.layer(DefaultBodyLimit::max(LARGEST_ABOUT))
		.route("/recordings/{id}/sound", put(keep).get(sound))
}

async fn list(State(accounts): State<Accounts>, jar: CookieJar) -> Result<Json<Listed>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let account = session.account;
	let recordings = accounts.0.records.recordings(account).await?;
	Ok(Json(Listed {
		account,
		recordings,
	}))
}

async fn about(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let records = &accounts.0.records;
	let found = records.recording(session.account, id, Piece::About).await?;
	let contents = found.ok_or(MISSING)?.bytes().await?;
	Ok(([(header::CONTENT_TYPE, "application/json")], contents))
}

async fn describe(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	about: Bytes,
) -> Result<Json<Kept>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let records = &accounts.0.records;
	serde_json::from_slice::<HashMap<String, &RawValue>>(&about).map_err(|_| NOT_ABOUT)?;
	if records.recording_removed(session.account, id).await? {
		return Err(GONE);
	}
	let version = records
		.describe_recording(session.account, id, about)
		.await?;
	Ok(Json(Kept { version }))
}

/// Keeps a recording as it arrives: the server hasn't the memory to hold it.
async fn keep(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	headers: HeaderMap,
	body: Body,
) -> Result<StatusCode, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let length: u64 = headers
		.get(header::CONTENT_LENGTH)
		.and_then(|value| value.to_str().ok()?.parse().ok())
		.ok_or(NO_LENGTH)?;
	if length > LARGEST {
		return Err(TOO_LARGE);
	}
	let records = &accounts.0.records;
	if records.recording_removed(session.account, id).await? {
		return Err(GONE);
	}
	let mut writing = records.write_sound(session.account, id).await?;
	let mut arrived = 0;
	let mut body = body.into_data_stream();
	while let Some(Ok(bytes)) = body.next().await {
		arrived += bytes.len() as u64;
		writing.put(bytes);
		writing.wait_for_capacity(AT_ONCE).await?;
	}
	if arrived != length {
		writing.abort().await?;
		return Err(CUT_SHORT);
	}
	writing.finish().await?;
	Ok(StatusCode::NO_CONTENT)
}

async fn sound(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let records = &accounts.0.records;
	let found = records.recording(session.account, id, Piece::Sound).await?;
	let found = found.ok_or(MISSING)?;
	let headers = [
		(header::CONTENT_TYPE, "application/octet-stream".to_owned()),
		(header::CONTENT_LENGTH, found.meta.size.to_string()),
		// It's compressed as sound already, or too large to do here.
		(header::CONTENT_ENCODING, "identity".to_owned()),
	];
	Ok((headers, Body::from_stream(found.into_stream())))
}

async fn remove(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
) -> Result<StatusCode, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let records = &accounts.0.records;
	records.remove_recording(session.account, id).await?;
	Ok(StatusCode::NO_CONTENT)
}
