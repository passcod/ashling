use std::fs;

use ashling_server::Helpers;
use axum::{
	Router,
	body::Body,
	http::{Request, Response, StatusCode, header},
};
use http_body_util::BodyExt;
use tempfile::TempDir;
use tower::ServiceExt;

struct Server {
	routes: Router,
	_editor: TempDir,
}

impl Server {
	fn new() -> Self {
		let editor = TempDir::new().expect("directory");
		let path = editor.path();
		fs::create_dir(path.join("assets")).expect("directory");
		fs::write(path.join("index.html"), "the editor").expect("file");
		fs::write(path.join("sw.js"), "the worker").expect("file");
		fs::write(path.join("assets/code-1a2b.js"), "the code").expect("file");
		fs::write(path.join("assets/core-3c4d.wasm"), "the core").expect("file");
		Self {
			routes: ashling_server::routes(path, None, Helpers::default()),
			_editor: editor,
		}
	}

	async fn get(&self, address: &str) -> Response<Body> {
		let request = Request::get(address).body(Body::empty()).expect("request");
		self.routes.clone().oneshot(request).await.expect("answer")
	}
}

async fn text(response: Response<Body>) -> String {
	let bytes = response
		.into_body()
		.collect()
		.await
		.expect("body")
		.to_bytes();
	String::from_utf8(bytes.to_vec()).expect("text")
}

fn header(response: &Response<Body>, name: header::HeaderName) -> &str {
	response.headers()[name].to_str().expect("text")
}

// spec: SRV#pages
#[tokio::test]
async fn the_home_page_is_rendered_and_leads_to_the_editor() {
	let response = Server::new().get("/").await;
	assert_eq!(response.status(), StatusCode::OK);
	let page = text(response).await;
	assert!(page.contains("<h1>Ashling</h1>"));
	assert!(page.contains(r#"href="/write/""#));
	assert!(!page.contains("<script"));
}

// spec: SRV#pages
#[tokio::test]
async fn the_home_page_and_privacy_policy_lead_to_each_other() {
	let server = Server::new();
	assert!(
		text(server.get("/").await)
			.await
			.contains(r#"href="/privacy""#)
	);
	let response = server.get("/privacy").await;
	assert_eq!(response.status(), StatusCode::OK);
	let page = text(response).await;
	assert!(page.contains("<h1>Privacy</h1>"));
	assert!(page.contains(r#"href="/""#));
	assert!(!page.contains("<script"));
}

// spec: SRV#addresses
#[tokio::test]
async fn the_editor_is_at_its_own_address() {
	let server = Server::new();
	let bare = server.get("/write").await;
	assert!(bare.status().is_redirection());
	assert_eq!(header(&bare, header::LOCATION), "/write/");
	assert_eq!(text(server.get("/write/").await).await, "the editor");
	assert_eq!(text(server.get("/write/sw.js").await).await, "the worker");
	assert_eq!(server.get("/healthz").await.status(), StatusCode::OK);
}

// spec: SRV#addresses
#[tokio::test]
async fn nothing_else_is_there() {
	let server = Server::new();
	for address in [
		"/nothing",
		"/index.html",
		"/api/account",
		"/write/nothing",
		"/write/assets/nothing.js",
		"/write/../Cargo.toml",
		"/write/%2e%2e/Cargo.toml",
		"/write/assets/%2e%2e/%2e%2e/Cargo.toml",
	] {
		assert_eq!(
			server.get(address).await.status(),
			StatusCode::NOT_FOUND,
			"{address}"
		);
	}
}

// spec: SRV#editor-files
#[tokio::test]
async fn only_files_named_after_their_contents_are_kept_for_good() {
	let server = Server::new();
	for address in ["/write/", "/write/sw.js"] {
		let response = server.get(address).await;
		assert_eq!(
			header(&response, header::CACHE_CONTROL),
			"no-cache",
			"{address}"
		);
	}
	let kept = server.get("/write/assets/core-3c4d.wasm").await;
	assert!(header(&kept, header::CACHE_CONTROL).contains("immutable"));
	assert_eq!(header(&kept, header::CONTENT_TYPE), "application/wasm");
	let missing = server.get("/write/assets/nothing.js").await;
	assert_eq!(header(&missing, header::CACHE_CONTROL), "no-store");
}

// spec: SRV#protection
#[tokio::test]
async fn every_answer_is_protected() {
	let server = Server::new();
	for address in ["/", "/write/", "/write/assets/code-1a2b.js", "/nothing"] {
		let response = server.get(address).await;
		let policy = header(&response, header::CONTENT_SECURITY_POLICY);
		assert!(policy.contains("default-src 'none'"), "{address}");
		assert!(policy.contains("frame-ancestors 'none'"), "{address}");
		assert_eq!(header(&response, header::REFERRER_POLICY), "no-referrer");
	}
}
