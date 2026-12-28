use std::{io, net::SocketAddr, path::PathBuf};

use clap::{Parser, Subcommand};
use tokio::{
	net::TcpListener,
	signal::unix::{SignalKind, signal},
};
use tracing::info;

/// Ashling's server.
#[derive(Parser)]
#[command(version)]
struct Args {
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
	},
}

#[tokio::main]
async fn main() -> io::Result<()> {
	tracing_subscriber::fmt::init();
	match Args::parse().command {
		Command::Serve { listen, editor } => {
			if !editor.join("index.html").is_file() {
				return Err(io::Error::new(
					io::ErrorKind::NotFound,
					format!("no built editor in {}", editor.display()),
				));
			}
			let mut interrupted = signal(SignalKind::interrupt())?;
			let mut terminated = signal(SignalKind::terminate())?;
			let listener = TcpListener::bind(listen).await?;
			info!("listening on http://{}", listener.local_addr()?);
			axum::serve(listener, ashling_server::routes(&editor))
				.with_graceful_shutdown(async move {
					tokio::select! {
						_ = interrupted.recv() => {}
						_ = terminated.recv() => {}
					}
					info!("shutting down");
				})
				.await
		}
	}
}
