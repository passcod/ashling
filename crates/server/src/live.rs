//! Passing sound on to be heard as it is made. Nothing of it is kept or logged.

use std::time::Duration;

use axum::{
	Extension,
	body::Bytes,
	extract::{
		Query, State,
		ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
	},
	http::StatusCode,
	response::Response,
};
use axum_extra::extract::CookieJar;
use data_encoding::BASE64;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::timeout;
use tokio_tungstenite::{
	connect_async,
	tungstenite::{self, client::IntoClientRequest},
};
use tracing::warn;
use webauthn_rs::prelude::Url;

use crate::{
	accounts::{Accounts, Refused},
	transcripts::{Transcriber, names},
};

const MODEL: &str = "scribe_v3_live";
/// The samples a second that the service takes.
const RATES: [u32; 5] = [16_000, 22_050, 24_000, 44_100, 48_000];
/// The most a message can hold, in bytes: a few seconds of sound.
const LARGEST: usize = 512 * 1024;
/// The most characters the service takes in all the names, as it goes.
const NAMES_LENGTH: usize = 1000;
const PATIENCE: Duration = Duration::from_secs(10);
/// How long to go without any sound, which comes even in silence.
const QUIET: Duration = Duration::from_secs(30);

/// What the browser sends to have what was said so far settled.
const SETTLE: &str = "settle";
/// How the browser is told that trying again won't help.
const USED_UP: u16 = 4000;
const LOST: u16 = 4001;

const BAD_RATE: Refused = Refused(
	StatusCode::BAD_REQUEST,
	"Sound can't be heard at that rate as it's made.",
);

#[derive(Deserialize)]
pub(crate) struct Asked {
	rate: u32,
	/// One to a line.
	#[serde(default)]
	names: String,
}

/// What the browser is told.
#[derive(Serialize)]
struct Heard {
	/// Everything since what was last settled.
	heard: String,
	settled: bool,
}

/// What the service says, of which only some matters here.
#[derive(Deserialize)]
struct Said {
	message_type: String,
	#[serde(default)]
	text: String,
	/// Only there when something is wrong.
	error: Option<serde_json::Value>,
}

// spec: DIC#writing-while-recording
pub(crate) async fn listen(
	State(accounts): State<Accounts>,
	Extension(transcriber): Extension<Transcriber>,
	jar: CookieJar,
	Query(asked): Query<Asked>,
	upgrade: WebSocketUpgrade,
) -> Result<Response, Refused> {
	accounts.signed_in(&jar).await?;
	if !RATES.contains(&asked.rate) {
		return Err(BAD_RATE);
	}
	let mut address = transcriber.live;
	ask(&mut address, asked.rate, names(&asked.names)?);
	let key = transcriber.key;
	Ok(upgrade
		.max_message_size(LARGEST)
		.on_upgrade(async move |mut browser| {
			let mut request = match address.as_str().into_client_request() {
				Ok(request) => request,
				Err(error) => return warn!("live recognition can't be asked for: {error}"),
			};
			request.headers_mut().insert("xi-api-key", key);
			let code = pass(&mut browser, request, asked.rate).await;
			let close = CloseFrame {
				code,
				reason: "".into(),
			};
			// It may have gone already.
			let _ = browser.send(Message::Close(Some(close))).await;
		}))
}

fn ask(address: &mut Url, rate: u32, names: Vec<String>) {
	let mut query = address.query_pairs_mut();
	query
		.append_pair("model_id", MODEL)
		.append_pair("audio_format", &format!("pcm_{rate}"))
		.append_pair("language_code", "en")
		// The editor says when, as it splits the recording itself.
		.append_pair("commit_strategy", "manual");
	let mut length = 0;
	for name in names {
		length += name.chars().count();
		if length > NAMES_LENGTH {
			break;
		}
		query.append_pair("keyterms", &name);
	}
}

/// Passes sound one way and words the other until either end stops. Returns why it did.
async fn pass(
	browser: &mut WebSocket,
	request: tungstenite::handshake::client::Request,
	rate: u32,
) -> u16 {
	let mut service = match timeout(PATIENCE, connect_async(request)).await {
		Ok(Ok((service, _))) => service,
		Ok(Err(tungstenite::Error::Http(refusal))) => {
			warn!("live recognition refused: {}", refusal.status());
			return if refusal.status().is_client_error() {
				USED_UP
			} else {
				LOST
			};
		}
		Ok(Err(error)) => {
			warn!("live recognition can't be reached: {error}");
			return LOST;
		}
		Err(_) => {
			warn!("live recognition didn't answer");
			return LOST;
		}
	};
	let sound = |sound: Bytes, commit: bool| {
		let said = json!({
			"message_type": "input_audio_chunk",
			"audio_base_64": BASE64.encode(&sound),
			"commit": commit,
			"sample_rate": rate,
		});
		tungstenite::Message::text(said.to_string())
	};
	loop {
		tokio::select! {
			said = timeout(QUIET, browser.recv()) => {
				let message = match said {
					Ok(Some(Ok(Message::Binary(bytes)))) => sound(bytes, false),
					Ok(Some(Ok(Message::Text(text)))) if text.as_str() == SETTLE => {
						sound(Bytes::new(), true)
					}
					Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
					_ => {
						let _ = service.close(None).await;
						return LOST;
					}
				};
				if service.send(message).await.is_err() {
					return LOST;
				}
			}
			said = service.next() => {
				let text = match said {
					Some(Ok(tungstenite::Message::Text(text))) => text,
					Some(Ok(tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_))) => continue,
					_ => return LOST,
				};
				let Ok(said) = serde_json::from_str::<Said>(&text) else {
					continue;
				};
				let settled = match said.message_type.as_str() {
					"partial_transcript" => false,
					"committed_transcript" => true,
					kind if said.error.is_some() => {
						warn!("live recognition stopped: {kind}");
						return match kind {
							"auth_error" | "quota_exceeded" | "unaccepted_terms" | "invalid_request" => USED_UP,
							_ => LOST,
						};
					}
					_ => continue,
				};
				let heard = Heard { heard: said.text, settled };
				let heard = serde_json::to_string(&heard).expect("only text");
				if browser.send(Message::Text(heard.into())).await.is_err() {
					return LOST;
				}
			}
		}
	}
}
