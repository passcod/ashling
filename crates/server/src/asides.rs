//! Sorting what an author said while dictating into what is meant for the text and what isn't.

use std::{
	env,
	path::PathBuf,
	sync::Arc,
	time::{Duration, Instant},
};

use ashling_core::{Aside, AsideKind, sentences};
use axum::{
	Extension, Json, Router,
	extract::{DefaultBodyLimit, State},
	http::StatusCode,
	routing::post,
};
use axum_extra::extract::CookieJar;
use copilot_sdk::{
	CliProgram, Client, ClientMode, ClientOptions, LogLevel, RuntimeConnection,
	SpawnedProcessOptions,
	rpc::{
		DecisionAnswer, DecisionContext, DecisionContextText, DecisionContextTextKind,
		DecisionOption, DecisionQuestion, DecisionQuestionChoice, DecisionQuestionChoiceKind,
		DecisionsAskRequest,
	},
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, OnceCell};
use tracing::{info, warn};
use webauthn_rs::prelude::Uuid;

use crate::accounts::{Accounts, Refused};

/// The most a transcript can take.
const LARGEST: usize = 1024 * 1024;
/// How many sentences to ask about at once, and how many to show before and after them.
const AT_ONCE: usize = 12;
const BEFORE: usize = 6;
const AFTER: usize = 3;
/// The longest a transcript can take.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// The longest an answer can take, in milliseconds.
const ANSWER: i32 = 30_000;

const INTRO: &str = "This is a transcript of an author dictating a story aloud. Besides the story, they say other things to themselves.";
const TEXT: &str = "story";
// spec: DIC#what-isnt-the-text
const KINDS: [(&str, Option<AsideKind>, &str); 7] = [
	(
		TEXT,
		None,
		"Text of the story itself: narration or dialogue, including unfinished or misheard sentences",
	),
	(
		"note",
		Some(AsideKind::Note),
		"The author's own thoughts about the story, its world or its wording, not part of the text",
	),
	(
		"instruction",
		Some(AsideKind::Instruction),
		"The author says how the text should be written, punctuated or formatted",
	),
	(
		"marker",
		Some(AsideKind::Marker),
		"The author says who is speaking, or that they are returning to the story or dialogue",
	),
	(
		"spelling",
		Some(AsideKind::Spelling),
		"The author spells out a name or word",
	),
	(
		"correction",
		Some(AsideKind::Correction),
		"The author replaces the wording they have just said",
	),
	(
		"retake",
		Some(AsideKind::Retake),
		"The author says a phrase again to get it right, with nothing new",
	),
];

const UNAVAILABLE: Refused = Refused(
	StatusCode::NOT_FOUND,
	"Notes and instructions can't be marked for this account.",
);
const FAILED: Refused = Refused(
	StatusCode::BAD_GATEWAY,
	"The service that tells them from the text couldn't be used.",
);

/// Some sentences of a transcript, with others around them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
	/// Every sentence shown, with its number in brackets.
	pub shown: String,
	/// The numbers of those to sort.
	pub sentences: Vec<usize>,
}

/// Something that can sort sentences.
pub trait Sort: Send + Sync {
	/// Gives the kind of each sentence of each passage in order, or nothing for the text itself
	/// or where it can't tell.
	fn sort(&self, passages: Vec<Passage>)
	-> BoxFuture<'_, Result<Vec<Option<AsideKind>>, String>>;
}

/// Sorts transcripts for the account that may use it.
#[derive(Clone)]
pub struct Sorter {
	sort: Arc<dyn Sort>,
	allowed: Arc<OnceCell<Uuid>>,
}

impl Sorter {
	pub fn new(sort: impl Sort + 'static) -> Self {
		Self {
			sort: Arc::new(sort),
			allowed: Arc::default(),
		}
	}
}

#[derive(Deserialize)]
struct Said {
	/// What was said just before, which isn't sorted.
	#[serde(default)]
	before: String,
	transcript: String,
}

#[derive(Serialize)]
struct Marked {
	marks: Vec<Aside>,
}

pub(crate) fn routes(sorter: Option<Sorter>) -> Router<Accounts> {
	sorter.map_or_else(Router::new, |sorter| {
		Router::new()
			.route("/asides", post(find))
			.layer(DefaultBodyLimit::max(LARGEST))
			.layer(Extension(sorter))
	})
}

/// Those before `start` are only shown.
fn passages(sentences: &[String], start: usize) -> Vec<Passage> {
	(start..sentences.len())
		.step_by(AT_ONCE)
		.map(|first| {
			let end = sentences.len().min(first + AT_ONCE);
			let shown = first.saturating_sub(BEFORE)..sentences.len().min(end + AFTER);
			let shown: Vec<_> = shown.map(|i| format!("[{i}] {}", sentences[i])).collect();
			Passage {
				shown: shown.join("\n"),
				sentences: (first..end).collect(),
			}
		})
		.collect()
}

fn split(said: &str) -> Vec<String> {
	let chars: Vec<char> = said.chars().collect();
	let ranges = sentences(said).into_iter();
	ranges.map(|range| chars[range].iter().collect()).collect()
}

// spec: DIC#what-isnt-the-text
async fn find(
	State(accounts): State<Accounts>,
	Extension(sorter): Extension<Sorter>,
	jar: CookieJar,
	Json(Said { before, transcript }): Json<Said>,
) -> Result<Json<Marked>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let first = async || accounts.0.records.first_account().await?.ok_or(UNAVAILABLE);
	if *sorter.allowed.get_or_try_init(first).await? != session.account {
		return Err(UNAVAILABLE);
	}

	let ranges = sentences(&transcript);
	let mut said = split(&before);
	let start = said.len().min(BEFORE);
	said.drain(..said.len() - start);
	said.extend(split(&transcript));
	if ranges.is_empty() {
		return Ok(Json(Marked { marks: Vec::new() }));
	}
	let sorted = sorter.sort.sort(passages(&said, start));
	let kinds = match tokio::time::timeout(PATIENCE, sorted).await {
		Ok(Ok(kinds)) => kinds,
		Ok(Err(why)) => {
			warn!("sorting a transcript failed: {why}");
			return Err(FAILED);
		}
		Err(_) => {
			warn!("sorting a transcript took too long");
			return Err(FAILED);
		}
	};
	let marks = ranges
		.into_iter()
		.zip(kinds)
		.filter_map(|(range, kind)| {
			kind.map(|kind| Aside {
				from: range.start,
				to: range.end,
				kind,
			})
		})
		.collect();
	Ok(Json(Marked { marks }))
}

/// GitHub Copilot's decision models, which can only choose between answers.
pub struct Copilot {
	runtime: PathBuf,
	token: String,
	/// The server hasn't the memory for several at once.
	turn: Mutex<()>,
}

impl Copilot {
	/// `runtime` is the program that comes with the SDK.
	pub fn new(runtime: PathBuf, token: String) -> Self {
		Self {
			runtime,
			token,
			turn: Mutex::default(),
		}
	}

	fn options(&self) -> ClientOptions {
		// It has no business with the server's other secrets.
		let secrets = env::vars_os()
			.map(|(name, _)| name)
			.filter(|name| name != "HTTPS_PROXY" && name != "SSL_CERT_FILE");
		let process = SpawnedProcessOptions::new()
			.with_program(CliProgram::Path(self.runtime.clone()))
			.with_working_directory(env::temp_dir())
			.with_env_remove(secrets)
			.with_owned(|owned| owned.with_base_directory(env::temp_dir().join("ashling-copilot")));
		ClientOptions::new(ClientMode::Empty)
			.with_runtime(RuntimeConnection::SpawnedStdio(process))
			.with_github(|github| {
				github
					.with_token(&self.token)
					.with_use_logged_in_user(false)
			})
			.with_observability(|observability| {
				observability
					.with_disable_client_telemetry(true)
					.with_log_level(LogLevel::None)
			})
	}

	async fn ask(
		&self,
		client: &Client,
		passages: Vec<Passage>,
	) -> Result<Vec<Option<AsideKind>>, String> {
		let began = Instant::now();
		let mut kinds = Vec::new();
		let requests = passages.len();
		for passage in passages {
			let asked = passage.sentences.len();
			let answers = client.decisions().ask(request(passage)).await;
			let answers = answers.map_err(|error| error.to_string())?.answers;
			if answers.len() != asked {
				return Err("some answers were missing".into());
			}
			kinds.extend(answers.into_iter().map(|answer| {
				match answer {
					DecisionAnswer::Choice(chosen) => KINDS
						.iter()
						.find(|(name, ..)| *name == chosen.value)
						.and_then(|(_, kind, _)| *kind),
					_ => None,
				}
			}));
		}
		info!(
			"sorted a transcript with {requests} requests in {:?}",
			began.elapsed()
		);
		Ok(kinds)
	}
}

fn request(passage: Passage) -> DecisionsAskRequest {
	let options: Vec<_> = KINDS
		.iter()
		.map(|(name, _, description)| DecisionOption {
			value: (*name).to_owned(),
			description: Some((*description).to_owned()),
		})
		.collect();
	let questions = passage.sentences.iter().map(|i| {
		DecisionQuestion::Choice(DecisionQuestionChoice {
			kind: DecisionQuestionChoiceKind::Choice,
			name: format!("s{i}"),
			instructions: format!("What is sentence [{i}]?"),
			options: options.clone(),
		})
	});
	DecisionsAskRequest {
		context: DecisionContext::Text(DecisionContextText {
			kind: DecisionContextTextKind::Text,
			text: format!("{INTRO}\n\n{}", passage.shown),
		}),
		questions: questions.collect(),
		git_hub_token: None,
		model: None,
		purpose: None,
		selection_id: None,
		timeout_ms: Some(ANSWER),
	}
}

impl Sort for Copilot {
	fn sort(
		&self,
		passages: Vec<Passage>,
	) -> BoxFuture<'_, Result<Vec<Option<AsideKind>>, String>> {
		Box::pin(async move {
			let _turn = self.turn.lock().await;
			// Started for each transcript, so that it takes no memory the rest of the time.
			let client = Client::start(self.options())
				.await
				.map_err(|error| error.to_string())?;
			let kinds = self.ask(&client, passages).await;
			if let Err(error) = client.stop().await {
				warn!("Copilot's runtime didn't stop as it should: {error}");
			}
			kinds
		})
	}
}
