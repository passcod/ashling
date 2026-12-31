//! Ashling's server: serves the home page and the editor, and keeps accounts.

use std::path::Path;

use axum::{
	Router,
	http::{HeaderName, HeaderValue, Response, StatusCode, header},
	response::{Html, Redirect},
	routing::get,
};
use tower_http::{
	compression::CompressionLayer, services::ServeDir, set_header::SetResponseHeaderLayer,
};

pub use accounts::Accounts;
pub use asides::{Copilot, Passage, Sort, Sorter};
pub use models::Sources;
pub use transcripts::Transcriber;

mod accounts;
mod asides;
mod desks;
mod documents;
mod live;
mod models;
mod recordings;
mod records;
mod transcripts;
mod upkeep;

const HOME: &str = include_str!("../../../homepage.md");
const PRIVACY: &str = include_str!("../../../privacy.md");

/// What the server has others do for authors, where it can.
#[derive(Clone, Default)]
pub struct Helpers {
	pub transcriber: Option<Transcriber>,
	pub sorter: Option<Sorter>,
}

/// Scripts, including the editor's WebAssembly, only from this server. Styles may also be inline:
/// the text editor writes its own as it goes.
const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
	style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
	media-src 'self' blob:; \
	worker-src 'self'; manifest-src 'self'; form-action 'none'; base-uri 'none'; \
	frame-ancestors 'none'";

/// Everything the server answers. `editor` is the directory holding the built editor.
/// Without `accounts`, only what works without one.
// spec: SRV#addresses
pub fn routes(editor: &Path, accounts: Option<Accounts>, helpers: Helpers) -> Router {
	let home = page("Ashling", HOME);
	let privacy = page("Privacy - Ashling", PRIVACY);
	let api = accounts.map_or_else(Router::new, |accounts| accounts.routes(helpers));
	Router::new()
		.nest("/api", api)
		.route("/", get(async move || Html(home)))
		.route("/privacy", get(async move || Html(privacy)))
		.route("/write", get(async || Redirect::permanent("/write/")))
		.nest_service("/write/", editor_files(editor))
		.route("/healthz", get(async || StatusCode::OK))
		.layer(CompressionLayer::new())
		// spec: SRV#protection
		.layer(always(header::CONTENT_SECURITY_POLICY, POLICY))
		.layer(always(header::REFERRER_POLICY, "no-referrer"))
		.layer(always(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
		.layer(always(
			header::STRICT_TRANSPORT_SECURITY,
			"max-age=31536000",
		))
}

fn always(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
	SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value))
}

// spec: SRV#editor-files
fn editor_files(editor: &Path) -> Router {
	Router::new()
		.nest_service(
			"/assets",
			Router::new()
				.fallback_service(ServeDir::new(editor.join("assets")))
				.layer(SetResponseHeaderLayer::overriding(
					header::CACHE_CONTROL,
					// The build names these after their contents. A missing one may yet appear.
					|response: &Response<_>| {
						Some(HeaderValue::from_static(
							if response.status() == StatusCode::NOT_FOUND {
								"no-store"
							} else {
								"public, max-age=31536000, immutable"
							},
						))
					},
				)),
		)
		.fallback_service(
			Router::new()
				.fallback_service(ServeDir::new(editor))
				.layer(always(header::CACHE_CONTROL, "no-cache")),
		)
}

// spec: SRV#pages
fn page(title: &str, markdown: &str) -> String {
	let mut body = String::new();
	pulldown_cmark::html::push_html(&mut body, pulldown_cmark::Parser::new(markdown));
	include_str!("page.html")
		.replace("{title}", title)
		.replace("{body}", &body)
}
