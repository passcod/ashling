//! Passing recordings on to be transcribed, so that the key to do it stays on the server.

use std::time::Duration;

use axum::{
	Extension, Json, Router,
	body::Body,
	extract::{Query, State},
	http::{HeaderMap, HeaderValue, StatusCode, header},
	routing::{any, post},
};
use axum_extra::extract::CookieJar;
use reqwest::{
	Client,
	multipart::{Form, Part},
};
use serde::{Deserialize, Serialize};
use tracing::warn;
use webauthn_rs::prelude::Url;

use crate::{
	accounts::{Accounts, Refused},
	live,
};

const MODEL: &str = "scribe_v3";
/// About twenty minutes as an uncompressed file, or most of a day as browsers record it.
const LARGEST: u64 = 200 * 1024 * 1024;
/// How long recognition can go without a word. It says nothing until it's done.
const PATIENCE: Duration = Duration::from_secs(10 * 60);

/// The most names a request can hint at, and the most characters and words in each.
const NAMES: usize = 100;
const NAME_LENGTH: usize = 50;
const NAME_WORDS: usize = 5;

const NO_LENGTH: Refused = Refused(StatusCode::LENGTH_REQUIRED, "That recording has no size.");
const TOO_LARGE: Refused = Refused(
	StatusCode::PAYLOAD_TOO_LARGE,
	"That recording is too large to transcribe. The limit is 200 MB.",
);
const BAD_NAMES: Refused = Refused(
	StatusCode::BAD_REQUEST,
	"There can be up to 100 names, each up to 50 characters and 5 words, without any brackets or backslashes.",
);
const UNREADABLE: Refused = Refused(
	StatusCode::UNPROCESSABLE_ENTITY,
	"The speech recognition service couldn't read that recording.",
);
const USED_UP: Refused = Refused(
	StatusCode::SERVICE_UNAVAILABLE,
	"Transcription isn't available: its limit is used up, or it isn't set up right.",
);
const FAILED: Refused = Refused(
	StatusCode::BAD_GATEWAY,
	"The speech recognition service couldn't be reached or didn't answer. Try again in a moment.",
);

/// Has a speech recognition service transcribe recordings.
#[derive(Clone)]
pub struct Transcriber {
	client: Client,
	address: Url,
	/// The same for sound as it is made.
	pub(crate) live: Url,
	pub(crate) key: HeaderValue,
}

impl Transcriber {
	/// `service` is where ElevenLabs is, and `key` is one it gave.
	pub fn new(service: Url, key: &str) -> Result<Self, Box<dyn std::error::Error>> {
		let mut key = HeaderValue::from_str(key)?;
		key.set_sensitive(true);
		let mut live = service.join("/v1/speech-to-text/realtime")?;
		let scheme = if service.scheme() == "http" {
			"ws"
		} else {
			"wss"
		};
		live.set_scheme(scheme).map_err(|()| "not a web address")?;
		Ok(Self {
			client: Client::builder()
				.connect_timeout(Duration::from_secs(10))
				.read_timeout(PATIENCE)
				.build()?,
			address: service.join("/v1/speech-to-text")?,
			live,
			key,
		})
	}
}

#[derive(Deserialize)]
struct Asked {
	/// One to a line.
	#[serde(default)]
	names: String,
}

#[derive(Serialize, Deserialize)]
struct Transcript {
	text: String,
}

pub(crate) fn routes(transcriber: Option<Transcriber>) -> Router<Accounts> {
	transcriber.map_or_else(Router::new, |transcriber| {
		Router::new()
			.route("/transcripts", post(transcribe))
			.route("/transcripts/live", any(live::listen))
			.layer(Extension(transcriber))
	})
}

pub(crate) fn names(lines: &str) -> Result<Vec<String>, Refused> {
	let names: Vec<String> = lines
		.lines()
		.map(str::trim)
		.filter(|name| !name.is_empty())
		.map(str::to_owned)
		.collect();
	let fine = names.len() <= NAMES
		&& names.iter().all(|name| {
			name.chars().count() <= NAME_LENGTH
				&& name.split_whitespace().count() <= NAME_WORDS
				&& !name.contains(['<', '>', '{', '}', '[', ']', '\\'])
		});
	fine.then_some(names).ok_or(BAD_NAMES)
}

// spec: DIC#transcription
async fn transcribe(
	State(accounts): State<Accounts>,
	Extension(transcriber): Extension<Transcriber>,
	jar: CookieJar,
	Query(asked): Query<Asked>,
	headers: HeaderMap,
	recording: Body,
) -> Result<Json<Transcript>, Refused> {
	accounts.signed_in(&jar).await?;
	let length = headers
		.get(header::CONTENT_LENGTH)
		.and_then(|value| value.to_str().ok()?.parse().ok())
		.ok_or(NO_LENGTH)?;
	if length > LARGEST {
		return Err(TOO_LARGE);
	}

	// Passed on as it arrives: the server hasn't the memory to hold it.
	let recording = reqwest::Body::wrap_stream(recording.into_data_stream());
	let recording = Part::stream_with_length(recording, length).file_name("recording");
	let mut form = Form::new()
		.text("model_id", MODEL)
		.text("language_code", "en")
		.text("numbers_format", "words")
		.text("tag_audio_events", "false");
	for name in names(&asked.names)? {
		form = form.text("keyterms", name);
	}
	let response = transcriber
		.client
		.post(transcriber.address)
		.header("xi-api-key", transcriber.key)
		.multipart(form.part("file", recording))
		.send()
		.await
		.map_err(|error| {
			warn!("transcribing failed: {error}");
			FAILED
		})?;

	let status = response.status();
	if !status.is_success() {
		let refusal: serde_json::Value = response.json().await.unwrap_or_default();
		warn!(
			"transcribing refused: {status} {}",
			refusal["detail"]["code"]
		);
		return Err(match status.as_u16() {
			401 | 402 | 403 | 429 => USED_UP,
			400 | 415 | 422 => UNREADABLE,
			_ => FAILED,
		});
	}
	response.json().await.map(Json).map_err(|error| {
		warn!("transcript unreadable: {error}");
		FAILED
	})
}
