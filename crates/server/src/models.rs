//! Keeping the models that browsers can recognise and tidy speech with, so that they come from here.

use std::error::Error;

use axum::{
	Json, Router,
	body::Body,
	extract::{Path, State},
	http::{HeaderMap, StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use axum_extra::extract::CookieJar;
use futures_util::StreamExt as _;
use reqwest::Client;
use serde::Serialize;
use tracing::info;
use webauthn_rs::prelude::Url;

use crate::accounts::{Accounts, Refused};

/// How many pieces of a file can be on their way to the storage. Each takes 5 MB of memory.
const AT_ONCE: usize = 2;

const LICENCE: &str = "LICENSE";

const MISSING: Refused = Refused(StatusCode::NOT_FOUND, "The server doesn't have that model.");
const BAD_RANGE: Refused = Refused(
	StatusCode::RANGE_NOT_SATISFIABLE,
	"The model has no such part.",
);

/// Where models are published, or what stands in for it.
pub struct Sources {
	pub hugging_face: Url,
	pub github: Url,
}

enum Source {
	/// The repository there. The version is the commit, so that what is published can't change what
	/// is run.
	HuggingFace(&'static str),
	/// The repository there. The version is the tag of a release, which can't have folders: its files
	/// have a dot in place of each slash.
	GitHub(&'static str),
}

/// A model as published.
struct Published {
	name: &'static str,
	source: Source,
	version: &'static str,
	/// What browsers need of it, and its licence, which has to go wherever they do.
	files: &'static [&'static str],
	/// The licence, where it was published with only the name of it.
	licence: Option<&'static str>,
}

const PUBLISHED: [Published; 6] = [
	Published {
		name: "qwen3-asr-0.6b",
		source: Source::HuggingFace("danyalmalik/Qwen3-ASR-0.6B-ONNX-WebGPU"),
		version: "c2726734e3517767a0764d7e89703fe24a8f039c",
		files: QWEN,
		licence: None,
	},
	Published {
		name: "qwen3-asr-1.7b",
		source: Source::HuggingFace("danyalmalik/Qwen3-ASR-1.7B-ONNX-WebGPU"),
		version: "f7ece79fec3493330534cb818f43fbff4b9deb24",
		files: QWEN,
		licence: None,
	},
	Published {
		name: "odesa-1-mini",
		source: Source::GitHub("passcod/ashling"),
		version: "odesa-1-mini-onnx-1",
		files: QWEN,
		licence: None,
	},
	Published {
		name: "cohere-transcribe-2",
		source: Source::HuggingFace("danyalmalik/Cohere-Transcribe-2-ONNX-WebGPU"),
		version: "7a19d44abc48dff23bbb90e75f784c6ca5c517ab",
		files: COHERE,
		licence: None,
	},
	Published {
		name: "parakeet-tdt-0.6b-v3",
		source: Source::HuggingFace("danyalmalik/Parakeet-TDT-0.6B-v3-ONNX-WebGPU"),
		version: "f79bb879d8f7dc0b60bab3682fe35d4ae7a90509",
		files: PARAKEET,
		licence: None,
	},
	Published {
		name: "gemma-4-e2b",
		source: Source::HuggingFace("onnx-community/gemma-4-E2B-it-ONNX"),
		version: "6f21c99d7e18237f8d2ce92aadfdbfeba877f63a",
		files: GEMMA,
		licence: Some(include_str!("../../../LICENSE-APACHE")),
	},
];

const QWEN: &[&str] = &[
	LICENCE,
	"tokenizer_config.json",
	"tokenizer.json",
	"lm/genai_config.json",
	"lm/model.onnx",
	"embed.onnx",
	"audio.onnx",
	"lm/model.onnx.data",
];

const COHERE: &[&str] = &[
	LICENCE,
	"config.json",
	"tokenizer_config.json",
	"tokenizer.json",
	"encoder.onnx",
	"decoder.onnx",
	"encoder.onnx.data",
];

const PARAKEET: &[&str] = &[
	LICENCE,
	"config.json",
	"tokenizer_config.json",
	"tokenizer.json",
	"encoder.onnx",
	"decoder.onnx",
	"joint.onnx",
];

/// Only what writes, without what sees and hears.
const GEMMA: &[&str] = &[
	LICENCE,
	"config.json",
	"tokenizer_config.json",
	"tokenizer.json",
	"onnx/embed_tokens_q4f16.onnx",
	"onnx/decoder_model_merged_q4f16.onnx",
	"onnx/embed_tokens_q4f16.onnx_data",
	"onnx/decoder_model_merged_q4f16.onnx_data",
];

#[derive(Serialize)]
struct Offered {
	name: &'static str,
	version: &'static str,
	files: Vec<Kept>,
}

#[derive(Serialize)]
struct Kept {
	name: &'static str,
	size: u64,
}

// spec: DIC#recognition-in-the-browser
pub(crate) fn routes() -> Router<Accounts> {
	Router::new()
		.route("/models", get(list))
		.route("/models/{name}/{version}/{*file}", get(file))
}

/// The models that the storage has all the files of.
async fn list(
	State(accounts): State<Accounts>,
	jar: CookieJar,
) -> Result<Json<Vec<Offered>>, Refused> {
	accounts.signed_in(&jar).await?;
	let mut offered = Vec::new();
	for &Published {
		name,
		version,
		files,
		..
	} in &PUBLISHED
	{
		let sizes = accounts.0.records.model(name, version).await?;
		let files = files.iter().map(|&file| {
			let size = *sizes.get(file)?;
			Some(Kept { name: file, size })
		});
		if let Some(files) = files.collect() {
			offered.push(Offered {
				name,
				version,
				files,
			});
		}
	}
	Ok(Json(offered))
}

async fn file(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path((name, version, file)): Path<(String, String, String)>,
	headers: HeaderMap,
) -> Result<Response, Refused> {
	accounts.signed_in(&jar).await?;
	// Nothing else in the storage can be asked for.
	let known = PUBLISHED.iter().any(|model| {
		model.name == name && model.version == version && model.files.contains(&file.as_str())
	});
	if !known {
		return Err(MISSING);
	}
	let from = headers
		.get(header::RANGE)
		.and_then(|range| range.to_str().ok()?.strip_prefix("bytes="))
		.and_then(|range| range.strip_suffix('-')?.parse().ok())
		.unwrap_or(0);
	let records = &accounts.0.records;
	let sizes = records.model(&name, &version).await?;
	let size = *sizes.get(file.as_str()).ok_or(MISSING)?;
	if from > 0 && from >= size {
		return Err(BAD_RANGE);
	}
	let found = records.model_file(&name, &version, &file, from).await?;
	let headers = [
		(header::CONTENT_TYPE, "application/octet-stream".to_owned()),
		(header::CONTENT_LENGTH, (size - from).to_string()),
		(header::ACCEPT_RANGES, "bytes".to_owned()),
		// Weights hardly get any smaller, and take a long time not to.
		(header::CONTENT_ENCODING, "identity".to_owned()),
		// The browser keeps them itself.
		(header::CACHE_CONTROL, "no-store".to_owned()),
	];
	let body = Body::from_stream(found.into_stream());
	if from == 0 {
		return Ok((headers, body).into_response());
	}
	let range = format!("bytes {from}-{}/{size}", size - 1);
	let headers = (headers, [(header::CONTENT_RANGE, range)]);
	Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
}

impl Accounts {
	/// Copies the models that aren't in the storage yet.
	pub async fn fetch_models(&self, sources: &Sources) -> Result<(), Box<dyn Error>> {
		let records = &self.0.records;
		let client = Client::new();
		for Published {
			name,
			source,
			version,
			files,
			licence,
		} in PUBLISHED
		{
			let kept = records.model(name, version).await?;
			for &file in files {
				if kept.contains_key(file) {
					info!("{name} has {file} already");
					continue;
				}
				if let Some(licence) = licence.filter(|_| file == LICENCE) {
					let mut writing = records.write_model_file(name, version, file).await?;
					writing.write(licence.as_bytes());
					writing.finish().await?;
					continue;
				}
				let address = match source {
					Source::HuggingFace(repository) => sources
						.hugging_face
						.join(&format!("/{repository}/resolve/{version}/{file}"))?,
					Source::GitHub(repository) => {
						let file = file.replace('/', ".");
						sources
							.github
							.join(&format!("/{repository}/releases/download/{version}/{file}"))?
					}
				};
				let response = client.get(address).send().await?.error_for_status()?;
				let size = response.content_length();
				info!(
					"fetching {file} of {name}, {} MB",
					size.unwrap_or_default() / 1_000_000
				);
				let mut writing = records.write_model_file(name, version, file).await?;
				let mut arrived = 0;
				let mut body = response.bytes_stream();
				while let Some(bytes) = body.next().await {
					let bytes = match bytes {
						Ok(bytes) => bytes,
						Err(error) => {
							writing.abort().await?;
							return Err(error.into());
						}
					};
					arrived += bytes.len() as u64;
					writing.put(bytes);
					writing.wait_for_capacity(AT_ONCE).await?;
				}
				if size.is_some_and(|size| size != arrived) {
					writing.abort().await?;
					return Err(format!("{file} of {name} didn't arrive in full").into());
				}
				writing.finish().await?;
			}
		}
		Ok(())
	}
}
