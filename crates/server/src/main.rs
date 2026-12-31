use std::{error::Error, io, net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use ashling_server::{Accounts, Copilot, Helpers, Sorter, Sources, Transcriber};
use chrono::NaiveDate;
use clap::{Args, Parser, Subcommand};
use object_store::{ObjectStore, RetryConfig, aws::AmazonS3Builder, memory::InMemory};
use tokio::{
	net::TcpListener,
	signal::unix::{SignalKind, signal},
};
use tracing::info;
use webauthn_rs::prelude::{Url, Uuid};

const ELEVENLABS: &str = "https://api.elevenlabs.io";
const HUGGING_FACE: &str = "https://huggingface.co";
const GITHUB: &str = "https://github.com";

/// Ashling's server.
#[derive(Parser)]
#[command(version)]
struct Arguments {
	#[command(subcommand)]
	command: Command,
}

#[derive(Subcommand)]
enum Command {
	/// Serve the home page and the editor.
	Serve {
		/// The address to listen on.
		#[arg(long, default_value = "127.0.0.1:8080")]
		listen: SocketAddr,
		/// The directory holding the built editor.
		#[arg(long, default_value = "web/dist")]
		editor: PathBuf,
		#[command(flatten)]
		storage: Storage,
		/// Keep accounts in memory until the server stops, and make an invite to try them with.
		#[arg(long, conflicts_with = "bucket")]
		in_memory: bool,
		/// The key to ElevenLabs, for transcribing. Without it, recordings can't be transcribed.
		#[arg(long, env = "ELEVENLABS_API_KEY", hide_env_values = true)]
		elevenlabs_api_key: Option<String>,
		/// Where ElevenLabs is, or something standing in for it.
		#[arg(long, default_value = ELEVENLABS)]
		elevenlabs: Url,
		/// A GitHub token that can use Copilot, for marking what isn't meant for the text. Only the
		/// first account gets to use it.
		#[arg(
			long,
			env = "COPILOT_GITHUB_TOKEN",
			hide_env_values = true,
			requires = "copilot_runtime"
		)]
		copilot_github_token: Option<String>,
		/// Copilot's runtime, with what it needs beside it.
		#[arg(long, env = "COPILOT_RUNTIME")]
		copilot_runtime: Option<PathBuf>,
	},
	/// List the backups of a document, or restore it as a separate document.
	Restore {
		/// The document's identifier, which is at the end of its address.
		document: Uuid,
		/// Restore it as it was backed up on this day, or last before it.
		#[arg(long)]
		day: Option<NaiveDate>,
		#[command(flatten)]
		storage: Storage,
	},
	/// Make an invite, and print the link to give someone.
	Invite {
		#[command(flatten)]
		storage: Storage,
	},
	/// Copy the models that browsers can recognise and tidy speech with to the bucket, about 8.4 GB, except
	/// what is there already.
	FetchModels {
		/// Where Hugging Face is, or something standing in for it.
		#[arg(long, default_value = HUGGING_FACE)]
		source: Url,
		/// Where GitHub is, or something standing in for it.
		#[arg(long, default_value = GITHUB)]
		github: Url,
		#[command(flatten)]
		storage: Storage,
	},
}

#[derive(Args)]
struct Storage {
	/// Where browsers reach the server. Passkeys are tied to it, so changing it locks everyone out.
	#[arg(long, env = "ASHLING_ORIGIN", default_value = "http://localhost:8080")]
	origin: Url,
	/// The bucket accounts are kept in. How to reach it comes from the usual AWS_ variables.
	#[arg(long, env = "BUCKET_NAME")]
	bucket: Option<String>,
}

impl Storage {
	fn accounts(self) -> Result<Option<Accounts>, Box<dyn Error>> {
		let Some(bucket) = self.bucket else {
			return Ok(None);
		};
		let store = AmazonS3Builder::from_env()
			.with_bucket_name(bucket)
			// Someone is waiting for the answer, so it's better to say soon that it isn't coming.
			.with_retry(RetryConfig {
				max_retries: 3,
				retry_timeout: Duration::from_secs(10),
				..RetryConfig::default()
			})
			.build()?;
		accounts(Arc::new(store), self.origin).map(Some)
	}
}

fn accounts(store: Arc<dyn ObjectStore>, origin: Url) -> Result<Accounts, Box<dyn Error>> {
	Ok(Accounts::new(store, origin)?)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
	tracing_subscriber::fmt().with_writer(io::stderr).init();
	match Arguments::parse().command {
		Command::Serve {
			listen,
			editor,
			storage,
			in_memory,
			elevenlabs_api_key,
			elevenlabs,
			copilot_github_token,
			copilot_runtime,
		} => {
			let accounts = if in_memory {
				let accounts = accounts(Arc::new(InMemory::new()), storage.origin)?;
				info!("invite: {}", accounts.invite().await?);
				Some(accounts)
			} else {
				storage.accounts()?
			};
			let transcriber = elevenlabs_api_key
				.map(|key| Transcriber::new(elevenlabs, &key))
				.transpose()?;
			let sorter = copilot_github_token
				.zip(copilot_runtime)
				.map(|(token, runtime)| Sorter::new(Copilot::new(runtime, token)));
			let helpers = Helpers {
				transcriber,
				sorter,
			};
			serve(listen, editor, accounts, helpers).await
		}
		Command::Restore {
			document,
			day,
			storage,
		} => {
			let accounts = storage.accounts()?.ok_or("no bucket with backups in it")?;
			if let Some(day) = day {
				let (day, id) = accounts.restore(document, day).await?;
				println!("The backup of {day} is now the document {id}.");
				println!("Restart the server for the author's devices to get it.");
			} else {
				for day in accounts.backups(document).await? {
					println!("{day}");
				}
			}
			Ok(())
		}
		Command::Invite { storage } => {
			let accounts = storage
				.accounts()?
				.ok_or("no bucket to keep the invite in")?;
			println!("{}", accounts.invite().await?);
			Ok(())
		}
		Command::FetchModels {
			source,
			github,
			storage,
		} => {
			let accounts = storage
				.accounts()?
				.ok_or("no bucket to keep the models in")?;
			let sources = Sources {
				hugging_face: source,
				github,
			};
			accounts.fetch_models(&sources).await
		}
	}
}

async fn serve(
	listen: SocketAddr,
	editor: PathBuf,
	accounts: Option<Accounts>,
	helpers: Helpers,
) -> Result<(), Box<dyn Error>> {
	if !editor.join("index.html").is_file() {
		return Err(format!("no built editor in {}", editor.display()).into());
	}
	if accounts.is_none() {
		info!("no bucket given, so there are no accounts");
	}
	if helpers.sorter.is_none() {
		info!("no way to use Copilot, so what isn't meant for the text won't be marked");
	}
	if helpers.transcriber.is_none() {
		info!("no key to a speech recognition service, so nothing can be transcribed");
	}
	if let Some(accounts) = accounts.clone() {
		tokio::spawn(accounts.keep_up());
	}
	let mut interrupted = signal(SignalKind::interrupt())?;
	let mut terminated = signal(SignalKind::terminate())?;
	let listener = TcpListener::bind(listen).await?;
	info!("listening on http://{}", listener.local_addr()?);
	axum::serve(
		listener,
		ashling_server::routes(&editor, accounts.clone(), helpers),
	)
	.with_graceful_shutdown(async move {
		tokio::select! {
			_ = interrupted.recv() => {}
			_ = terminated.recv() => {}
		}
		info!("shutting down");
		if let Some(accounts) = accounts {
			accounts.close();
		}
	})
	.await?;
	Ok(())
}
