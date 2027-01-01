use std::{collections::BTreeMap, path::Path, sync::Arc};

use ashling_core::AsideKind;
use ashling_server::{Accounts, Helpers, Passage, Sort, Sorter, Sources, Transcriber};
use axum::{
	Router,
	body::Body,
	extract::{RawQuery, WebSocketUpgrade, ws},
	http::{HeaderMap, Request, StatusCode, header},
	routing::{any, post},
};
use futures_util::{SinkExt, StreamExt, future::BoxFuture};
use http_body_util::BodyExt;
use object_store::{ObjectStore, ObjectStoreExt, memory::InMemory, path::Path as Key};
use passkey::{
	authenticator::{Authenticator, UiHint, UserCheck, UserValidationMethod},
	client::{Client, DefaultClientData},
	crypto::rust_crypto::RustCryptoBackend,
};
use passkey_types::{
	Passkey,
	ctap2::{Aaguid, Ctap2Error},
};
use public_suffix::PublicSuffixList;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest};
use tower::ServiceExt;
use webauthn_rs::prelude::{Url, Uuid};

const ORIGIN: &str = "https://ashling.example.com";

/// Whether the author gives a fingerprint when asked.
struct Author {
	verified: bool,
}

#[async_trait::async_trait]
impl UserValidationMethod for Author {
	type PasskeyItem = Passkey;

	async fn check_user<'a>(
		&self,
		_hint: UiHint<'a, Passkey>,
		_presence: bool,
		_verification: bool,
	) -> Result<UserCheck, Ctap2Error> {
		Ok(UserCheck {
			presence: true,
			verification: self.verified,
		})
	}

	fn is_presence_enabled(&self) -> bool {
		true
	}

	fn is_verification_enabled(&self) -> Option<bool> {
		Some(true)
	}
}

struct Answer {
	status: StatusCode,
	cookie: Option<String>,
	body: Value,
}

struct Server {
	store: Arc<InMemory>,
	accounts: Accounts,
	routes: Router,
}

impl Server {
	fn new() -> Self {
		Self::over(Arc::new(InMemory::new()))
	}

	fn over(store: Arc<InMemory>) -> Self {
		let origin = Url::parse(ORIGIN).expect("address");
		let accounts = Accounts::new(store.clone(), origin).expect("accounts");
		Self {
			store,
			routes: ashling_server::routes(
				Path::new("nowhere"),
				Some(accounts.clone()),
				Helpers::default(),
			),
			accounts,
		}
	}

	/// A server that has recordings transcribed by `service`.
	async fn transcribing(service: Router) -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.expect("port");
		let address = format!("http://{}", listener.local_addr().expect("address"));
		tokio::spawn(async move { axum::serve(listener, service).await });
		let address = Url::parse(&address).expect("address");
		let transcriber = Transcriber::new(address, "the key").expect("transcriber");
		let mut server = Self::new();
		server.routes = ashling_server::routes(
			Path::new("nowhere"),
			Some(server.accounts.clone()),
			Helpers {
				transcriber: Some(transcriber),
				..Helpers::default()
			},
		);
		server
	}

	async fn code(&self) -> String {
		let link = self.accounts.invite().await.expect("invite");
		let (address, code) = link.split_once("#invite/").expect("code in the fragment");
		assert_eq!(address, format!("{ORIGIN}/write/"));
		code.to_owned()
	}

	async fn send(&self, request: Request<Body>) -> Answer {
		let response = self.routes.clone().oneshot(request).await.expect("answer");
		let status = response.status();
		let cookie = response.headers().get(header::SET_COOKIE);
		let cookie = cookie.map(|value| value.to_str().expect("text").to_owned());
		let bytes = response
			.into_body()
			.collect()
			.await
			.expect("body")
			.to_bytes();
		Answer {
			status,
			cookie,
			body: serde_json::from_slice(&bytes)
				.unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into()),
		}
	}

	async fn kept(&self, under: &str) -> Vec<(Key, Value)> {
		let mut all = Vec::new();
		let list = self.store.list_with_delimiter(Some(&under.into())).await;
		for object in list.expect("list").objects {
			let bytes = self.store.get(&object.location).await.expect("object");
			let bytes = bytes.bytes().await.expect("bytes");
			all.push((
				object.location,
				serde_json::from_slice(&bytes).expect("JSON"),
			));
		}
		all
	}
}

/// A browser, and the passkey its device holds.
struct Device {
	client: Client<Option<Passkey>, Author, RustCryptoBackend, PublicSuffixList, ()>,
	cookie: Option<String>,
}

impl Device {
	fn new() -> Self {
		Self::with(Author { verified: true })
	}

	fn with(author: Author) -> Self {
		let authenticator =
			Authenticator::new(Aaguid::new_empty(), None, author, RustCryptoBackend);
		Self {
			client: Client::new(authenticator),
			cookie: None,
		}
	}

	async fn ask(&mut self, server: &Server, method: &str, address: &str, body: Value) -> Answer {
		let mut request = Request::builder()
			.method(method)
			.uri(address)
			.header(header::CONTENT_TYPE, "application/json");
		if let Some(cookie) = &self.cookie {
			request = request.header(header::COOKIE, cookie);
		}
		let request = request.body(body.to_string().into()).expect("request");
		let answer = server.send(request).await;
		if let Some(cookie) = &answer.cookie {
			self.cookie = Some(cookie.split(';').next().expect("cookie").to_owned());
		}
		answer
	}

	async fn make(&mut self, started: &Value) -> Value {
		let options = serde_json::from_value(started["options"].clone()).expect("options");
		let origin = Url::parse(ORIGIN).expect("address");
		let made = self
			.client
			.register(&origin, options, DefaultClientData)
			.await;
		json!({ "ceremony": started["ceremony"], "credential": made.expect("passkey") })
	}

	async fn use_passkey(&mut self, started: &Value, origin: &str) -> Value {
		let options = serde_json::from_value(started["options"].clone()).expect("options");
		let origin = Url::parse(origin).expect("address");
		let used = self
			.client
			.authenticate(&origin, options, DefaultClientData)
			.await;
		json!({ "ceremony": started["ceremony"], "credential": used.expect("passkey") })
	}

	async fn create(&mut self, server: &Server, code: &str) -> Answer {
		let started = self
			.ask(server, "POST", "/api/accounts", json!({ "invite": code }))
			.await;
		if started.status != StatusCode::OK {
			return started;
		}
		let made = self.make(&started.body).await;
		self.ask(server, "POST", "/api/accounts/finish", made).await
	}

	async fn sign_in(&mut self, server: &Server) -> Answer {
		let started = self.ask(server, "POST", "/api/session", json!({})).await;
		let used = self.use_passkey(&started.body, ORIGIN).await;
		self.ask(server, "POST", "/api/session/finish", used).await
	}

	/// Adds the passkey of `other` to the account this one is signed in to.
	async fn add(&mut self, server: &Server, other: &mut Self) -> Answer {
		let started = self.ask(server, "POST", "/api/passkeys", json!({})).await;
		let made = other.make(&started.body).await;
		self.ask(server, "POST", "/api/passkeys/finish", made).await
	}

	async fn account(&mut self, server: &Server) -> Answer {
		self.ask(server, "GET", "/api/account", json!({})).await
	}
}

// spec: ACC#passkeys
#[tokio::test]
async fn an_invited_author_can_sign_out_and_in_again() {
	let server = Server::new();
	let mut device = Device::new();
	assert_eq!(
		device.account(&server).await.status,
		StatusCode::UNAUTHORIZED
	);

	let created = device.create(&server, &server.code().await).await;
	assert_eq!(created.status, StatusCode::OK, "{}", created.body);
	let account = device.account(&server).await;
	assert_eq!(account.body["id"], created.body["id"]);
	assert_eq!(account.body["passkeys"][0]["here"], true);

	let old = device.cookie.clone();
	device
		.ask(&server, "DELETE", "/api/session", json!({}))
		.await;
	device.cookie = old;
	// spec: ACC#sessions
	assert_eq!(
		device.account(&server).await.status,
		StatusCode::UNAUTHORIZED
	);

	let again = device.sign_in(&server).await;
	assert_eq!(again.status, StatusCode::OK, "{}", again.body);
	assert_eq!(again.body["id"], created.body["id"]);
	assert_eq!(device.account(&server).await.status, StatusCode::OK);
}

// spec: ACC#invites
#[tokio::test]
async fn an_invite_makes_one_account() {
	let server = Server::new();
	let code = server.code().await;
	assert_eq!(
		Device::new().create(&server, "wrong").await.status,
		StatusCode::FORBIDDEN
	);

	let (mut one, mut two) = (Device::new(), Device::new());
	let invite = json!({ "invite": format!(" {} ", code.to_uppercase()) });
	let first = one
		.ask(&server, "POST", "/api/accounts", invite.clone())
		.await;
	let second = two
		.ask(&server, "POST", "/api/accounts", invite.clone())
		.await;
	let first = one.make(&first.body).await;
	let second = two.make(&second.body).await;
	let (first, second) = tokio::join!(
		one.ask(&server, "POST", "/api/accounts/finish", first),
		two.ask(&server, "POST", "/api/accounts/finish", second),
	);
	let mut statuses = [first.status, second.status];
	statuses.sort();
	assert_eq!(statuses, [StatusCode::OK, StatusCode::FORBIDDEN]);
	assert_eq!(server.kept("accounts").await.len(), 1);

	assert_eq!(
		Device::new().create(&server, &code).await.status,
		StatusCode::FORBIDDEN
	);
}

// spec: ACC#what-is-kept
#[tokio::test]
async fn nothing_kept_can_be_used_to_get_in() {
	let server = Server::new();
	let code = server.code().await;
	let mut device = Device::new();
	device.create(&server, &code).await;
	let cookie = device.cookie.clone().expect("cookie");
	let secret = cookie.split_once('.').expect("secret").1;
	for (key, value) in [server.kept("invites").await, server.kept("accounts").await].concat() {
		let kept = format!("{key} {value}");
		assert!(!kept.contains(&code), "{kept}");
		assert!(!kept.contains(secret), "{kept}");
		assert_eq!(value["version"], 1);
	}
}

// spec: ACC#passkeys
#[tokio::test]
async fn removing_a_passkey_signs_out_where_it_was_used() {
	let server = Server::new();
	let (mut computer, mut phone) = (Device::new(), Device::new());
	let created = computer.create(&server, &server.code().await).await;
	let only = created.body["passkeys"][0]["id"]
		.as_str()
		.expect("id")
		.to_owned();
	let only = format!("/api/passkeys/{only}");
	let refused = computer.ask(&server, "DELETE", &only, json!({})).await;
	assert_eq!(refused.status, StatusCode::CONFLICT);

	let added = computer.add(&server, &mut phone).await;
	assert_eq!(added.status, StatusCode::OK, "{}", added.body);
	assert_eq!(added.body["passkeys"].as_array().expect("list").len(), 2);
	let signed_in = phone.sign_in(&server).await;
	assert_eq!(signed_in.body["id"], created.body["id"]);
	assert_eq!(signed_in.body["passkeys"][1]["here"], true);

	let removed = phone.ask(&server, "DELETE", &only, json!({})).await;
	assert_eq!(removed.status, StatusCode::NO_CONTENT);
	assert_eq!(
		computer.account(&server).await.status,
		StatusCode::UNAUTHORIZED
	);
	assert_eq!(
		computer.sign_in(&server).await.status,
		StatusCode::FORBIDDEN
	);
	assert_eq!(phone.account(&server).await.status, StatusCode::OK);
}

// spec: ACC#passkeys
#[tokio::test]
async fn passkeys_can_be_named_and_renamed() {
	let server = Server::new();
	let mut device = Device::new();
	let created = device.create(&server, &server.code().await).await;
	assert_eq!(created.body["passkeys"][0]["name"], "");
	let id = created.body["passkeys"][0]["id"].as_str().expect("id");
	let address = format!("/api/passkeys/{id}");
	for (name, kept) in [(" Laptop ", "Laptop"), ("Tāwhiri", "Tāwhiri"), ("", "")] {
		let renamed = device
			.ask(&server, "PATCH", &address, json!({ "name": name }))
			.await;
		assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
		let account = device.account(&server).await;
		assert_eq!(account.body["passkeys"][0]["name"], kept);
	}
	for (address, name, status) in [
		(address.as_str(), "ā".repeat(100), StatusCode::OK),
		(address.as_str(), "ā".repeat(101), StatusCode::BAD_REQUEST),
		("/api/passkeys/other", "x".into(), StatusCode::NOT_FOUND),
	] {
		let answer = device
			.ask(&server, "PATCH", address, json!({ "name": name }))
			.await;
		assert_eq!(answer.status, status);
	}
	let stranger = Device::new()
		.ask(&server, "PATCH", &address, json!({ "name": "mine" }))
		.await;
	assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
}

// spec: ACC#defaults
#[tokio::test]
async fn defaults_are_the_same_on_every_device() {
	let server = Server::new();
	let mut device = Device::new();
	let created = device.create(&server, &server.code().await).await;
	assert_eq!(created.body["style"], json!({}));
	for (style, kept) in [
		(
			json!({ "paragraphs": "indent", "new": "x" }),
			json!({ "paragraphs": "indent", "new": "x" }),
		),
		(json!({ "new": null }), json!({ "paragraphs": "indent" })),
	] {
		let body = json!({ "style": style });
		let changed = device.ask(&server, "PATCH", "/api/account", body).await;
		assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
		assert_eq!(changed.body["style"], kept);
		assert_eq!(device.sign_in(&server).await.body["style"], kept);
	}
	let many: BTreeMap<String, &str> = (0..51).map(|i| (i.to_string(), "x")).collect();
	for style in [json!({ "x": "ā".repeat(51) }), json!(many)] {
		let body = json!({ "style": style });
		let refused = device.ask(&server, "PATCH", "/api/account", body).await;
		assert_eq!(refused.status, StatusCode::BAD_REQUEST);
	}
	let body = json!({ "style": {} });
	let stranger = Device::new()
		.ask(&server, "PATCH", "/api/account", body)
		.await;
	assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
}

// spec: ACC#passkeys
#[tokio::test]
async fn an_answer_works_once_and_only_for_what_it_answers() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;

	let started = device.ask(&server, "POST", "/api/session", json!({})).await;
	let used = device.use_passkey(&started.body, ORIGIN).await;
	let once = device
		.ask(&server, "POST", "/api/session/finish", used.clone())
		.await;
	assert_eq!(once.status, StatusCode::OK);
	let twice = device
		.ask(&server, "POST", "/api/session/finish", used.clone())
		.await;
	assert_eq!(twice.status, StatusCode::GONE);

	let other = device.ask(&server, "POST", "/api/session", json!({})).await;
	let mut mixed = used;
	mixed["ceremony"] = other.body["ceremony"].clone();
	let mixed = device
		.ask(&server, "POST", "/api/session/finish", mixed)
		.await;
	assert_eq!(mixed.status, StatusCode::FORBIDDEN);
}

// spec: ACC#passkeys
#[tokio::test]
async fn an_unchecked_author_is_refused() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let passkey = device.client.authenticator().store().clone();

	let mut thief = Device::with(Author { verified: false });
	*thief.client.authenticator_mut().store_mut() = passkey;
	let mut started = thief.ask(&server, "POST", "/api/session", json!({})).await;
	// The thief's browser doesn't insist on the check, so the server has to.
	started.body["options"]["publicKey"]["userVerification"] = "discouraged".into();
	let used = thief.use_passkey(&started.body, ORIGIN).await;
	let refused = thief
		.ask(&server, "POST", "/api/session/finish", used)
		.await;
	assert_eq!(refused.status, StatusCode::FORBIDDEN);
}

// spec: ACC#sessions
#[tokio::test]
async fn sessions_last_180_days_and_outlive_the_server() {
	let server = Server::new();
	let mut device = Device::new();
	let created = device.create(&server, &server.code().await).await;
	let cookie = created.cookie.expect("cookie");
	for part in [
		"__Host-",
		"Secure",
		"HttpOnly",
		"SameSite=Strict",
		"Max-Age=15552000",
	] {
		assert!(cookie.contains(part), "{cookie}");
	}

	let server = Server::over(server.store);
	assert_eq!(device.account(&server).await.status, StatusCode::OK);

	let (key, mut account) = server.kept("accounts").await.remove(0);
	let began = account["sessions"][0]["began"].as_u64().expect("date");
	account["sessions"][0]["began"] = (began - 180 * 24 * 60 * 60 * 1000).into();
	let aged = account.to_string().into_bytes();
	server.store.put(&key, aged.into()).await.expect("kept");
	let server = Server::over(server.store);
	assert_eq!(
		device.account(&server).await.status,
		StatusCode::UNAUTHORIZED
	);
}

// spec: ACC#sessions
#[tokio::test]
async fn other_sites_are_refused() {
	let server = Server::new();
	for (name, value, status) in [
		("sec-fetch-site", "same-origin", StatusCode::OK),
		("sec-fetch-site", "same-site", StatusCode::FORBIDDEN),
		("sec-fetch-site", "cross-site", StatusCode::FORBIDDEN),
		("origin", ORIGIN, StatusCode::OK),
		("origin", "https://example.com", StatusCode::FORBIDDEN),
	] {
		let request = Request::post("/api/session").header(name, value);
		let answer = server
			.send(request.body(Body::empty()).expect("request"))
			.await;
		assert_eq!(answer.status, status, "{name}: {value}");
	}
}

// spec: ACC#what-is-kept
#[tokio::test]
async fn signing_in_twice_at_once_loses_neither_session() {
	let server = Server::new();
	let (mut one, mut two) = (Device::new(), Device::new());
	one.create(&server, &server.code().await).await;
	*two.client.authenticator_mut().store_mut() = one.client.authenticator().store().clone();
	let (first, second) = tokio::join!(one.sign_in(&server), two.sign_in(&server));
	assert_eq!(
		(first.status, second.status),
		(StatusCode::OK, StatusCode::OK)
	);
	assert_eq!(one.account(&server).await.status, StatusCode::OK);
	assert_eq!(two.account(&server).await.status, StatusCode::OK);
}

impl Device {
	async fn put(&self, server: &Server, id: &str, version: Option<&str>, body: &str) -> Answer {
		let (condition, version) = version.map_or(("if-none-match", "*"), |v| ("if-match", v));
		let request = Request::put(format!("/api/documents/{id}"))
			.header(header::COOKIE, self.cookie.as_deref().unwrap_or_default())
			.header(condition, version);
		server
			.send(request.body(body.to_owned().into()).expect("request"))
			.await
	}

	async fn list(&mut self, server: &Server) -> Value {
		self.ask(server, "GET", "/api/documents", json!({}))
			.await
			.body["documents"]
			.clone()
	}
}

const DOCUMENT: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

// spec: SYN#conflicts
#[tokio::test]
async fn an_upload_only_replaces_the_version_it_was_made_from() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	assert_eq!(device.list(&server).await, json!({}));

	let first = device.put(&server, DOCUMENT, None, "one").await;
	assert_eq!(first.status, StatusCode::OK, "{}", first.body);
	let first = first.body["version"].as_str().expect("version").to_owned();
	assert_eq!(device.list(&server).await, json!({ DOCUMENT: first }));

	let second = device.put(&server, DOCUMENT, Some(&first), "two").await;
	let second = second.body["version"].as_str().expect("version").to_owned();
	for stale in [Some(first.as_str()), None] {
		let refused = device.put(&server, DOCUMENT, stale, "three").await;
		assert_eq!(refused.status, StatusCode::PRECONDITION_FAILED);
	}
	let missing = "00000000-0000-4000-8000-000000000000";
	let refused = device.put(&server, missing, Some(&first), "three").await;
	assert_eq!(refused.status, StatusCode::PRECONDITION_FAILED);
	assert_eq!(device.list(&server).await, json!({ DOCUMENT: second }));

	let address = format!("/api/documents/{DOCUMENT}");
	let kept = device.ask(&server, "GET", &address, json!({})).await;
	assert_eq!(kept.body, "two");

	let server = Server::over(server.store);
	assert_eq!(device.list(&server).await, json!({ DOCUMENT: second }));
}

// spec: SYN#documents-in-an-account
#[tokio::test]
async fn documents_are_only_for_their_account() {
	let server = Server::new();
	let (mut one, mut two) = (Device::new(), Device::new());
	one.create(&server, &server.code().await).await;
	two.create(&server, &server.code().await).await;
	one.put(&server, DOCUMENT, None, "secret").await;
	let address = format!("/api/documents/{DOCUMENT}");
	assert_eq!(two.list(&server).await, json!({}));
	let refused = two.ask(&server, "GET", &address, json!({})).await;
	assert_eq!(refused.status, StatusCode::NOT_FOUND);

	let nobody = Device::new();
	let refused = nobody.put(&server, DOCUMENT, None, "x").await;
	assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
	for address in ["/api/documents", "/api/documents/changes", &address] {
		let refused = Device::new().ask(&server, "GET", address, json!({})).await;
		assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
	}
}

// spec: SYN#fetching
#[tokio::test]
async fn devices_are_told_of_changes_until_the_server_stops() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let cookie = device.cookie.clone().expect("cookie");
	let request = Request::get("/api/documents/changes").header(header::COOKIE, cookie);
	let request = request.body(Body::empty()).expect("request");
	let response = server
		.routes
		.clone()
		.oneshot(request)
		.await
		.expect("answer");
	device.put(&server, DOCUMENT, None, "one").await;
	server.accounts.close();
	let told = response
		.into_body()
		.collect()
		.await
		.expect("an end")
		.to_bytes();
	let told = String::from_utf8_lossy(&told);
	assert!(told.contains("event: ready\ndata: "), "{told}");
	assert!(told.contains(DOCUMENT), "{told}");
}

const HERE: &str = "11111111-1111-4111-8111-111111111111";
const THERE: &str = "22222222-2222-4222-8222-222222222222";

/// What a tab is told, for as long as this is kept.
struct Tab(Body);

impl Device {
	async fn listen(&self, server: &Server, tab: &str) -> Tab {
		let request = Request::get(format!("/api/documents/changes?tab={tab}"))
			.header(header::COOKIE, self.cookie.clone().expect("cookie"));
		let request = request.body(Body::empty()).expect("request");
		let answer = server.routes.clone().oneshot(request).await;
		Tab(answer.expect("answer").into_body())
	}

	async fn desk(&mut self, server: &Server, path: &str, what: Value) -> Value {
		let address = format!("/api/documents/{DOCUMENT}/{path}");
		let answer = self.ask(server, "POST", &address, what).await;
		assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
		answer.body
	}

	async fn live(&mut self, server: &Server) -> Value {
		let address = format!("/api/documents/{DOCUMENT}/live");
		self.ask(server, "GET", &address, json!({})).await.body
	}
}

impl Tab {
	async fn told(self, server: &Server) -> String {
		server.accounts.close();
		let told = self.0.collect().await.expect("an end").to_bytes();
		String::from_utf8_lossy(&told).into_owned()
	}
}

// spec: SYN#writing
#[tokio::test]
async fn one_tab_writes_at_a_time() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let here = device.listen(&server, HERE).await;
	let there = device.listen(&server, THERE).await;

	let claimed = device
		.desk(&server, "writer", json!({ "tab": HERE, "how": "free" }))
		.await;
	assert_eq!(claimed["writer"], HERE);
	for how in ["free", "ask"] {
		let refused = device
			.desk(&server, "writer", json!({ "tab": THERE, "how": how }))
			.await;
		assert_eq!(refused["writer"], HERE);
	}

	let released = device
		.desk(
			&server,
			"writer/release",
			json!({ "tab": HERE, "to": THERE }),
		)
		.await;
	assert_eq!(released["writer"], THERE);
	let late = device
		.desk(&server, "writer/release", json!({ "tab": HERE }))
		.await;
	assert_eq!(late["writer"], THERE, "only the writer can let go");
	let forced = device
		.desk(&server, "writer", json!({ "tab": HERE, "how": "force" }))
		.await;
	assert_eq!(forced["writer"], HERE);

	drop(there);
	let gone = device
		.desk(
			&server,
			"writer/release",
			json!({ "tab": HERE, "to": THERE }),
		)
		.await;
	assert_eq!(gone["writer"], Value::Null, "nobody is left to write");
	let told = here.told(&server).await;
	assert!(told.contains("event: asked"), "{told}");
	assert!(told.contains("event: writer"), "{told}");
}

// spec: SYN#writing
#[tokio::test]
async fn what_is_written_is_passed_on_before_it_is_uploaded() {
	let server = Server::new();
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let there = device.listen(&server, THERE).await;
	let base = json!({ "version": "one", "at": 3, "changes": ["d"] });
	let claim = json!({ "tab": HERE, "how": "free", "base": base });
	assert_eq!(device.desk(&server, "writer", claim).await["end"], 4);

	let written = json!({ "tab": HERE, "from": 4, "changes": ["e", "f"] });
	let end = device.desk(&server, "live", written).await["end"].clone();
	assert_eq!(end, 6);
	let gap = json!({ "tab": HERE, "from": 9, "changes": ["j"] });
	assert_eq!(device.desk(&server, "live", gap).await["end"], 6);
	let other = json!({ "tab": THERE, "from": 6, "changes": ["x"] });
	device.desk(&server, "live", other).await;
	let live = json!({ "writer": HERE, "version": "one", "at": 3, "changes": ["d", "e", "f"] });
	assert_eq!(device.live(&server).await, live);

	let request = Request::put(format!("/api/documents/{DOCUMENT}"))
		.header(header::COOKIE, device.cookie.clone().expect("cookie"))
		.header("if-none-match", "*")
		.header("x-ashling-tab", HERE)
		.header("x-ashling-at", "5")
		.body("abcde".into())
		.expect("request");
	let kept = server.send(request).await.body["version"].clone();
	let live = json!({ "writer": HERE, "version": kept, "at": 5, "changes": ["f"] });
	assert_eq!(device.live(&server).await, live);

	device
		.put(&server, DOCUMENT, kept.as_str(), "from elsewhere")
		.await;
	assert_eq!(device.live(&server).await, Value::Null);
	let told = there.told(&server).await;
	assert!(told.contains("event: written"), "{told}");
}

const RECORDING: &str = "not really a recording";

async fn transcribe(server: &Server, device: &Device, names: &str) -> Answer {
	let request = Request::post(format!("/api/transcripts?names={names}"))
		.header(header::CONTENT_LENGTH, RECORDING.len())
		.header(header::COOKIE, device.cookie.as_deref().unwrap_or("none=0"));
	let request = request.body(RECORDING.into()).expect("request");
	server.send(request).await
}

/// Answers with what it was asked.
async fn heard(headers: HeaderMap, form: String) -> String {
	assert_eq!(headers["xi-api-key"], "the key");
	json!({ "text": form, "language_code": "eng" }).to_string()
}

// spec: DIC#transcription
#[tokio::test]
async fn recordings_are_transcribed_for_those_signed_in() {
	let service = Router::new().route("/v1/speech-to-text", post(heard));
	let server = Server::transcribing(service).await;
	let mut device = Device::new();
	assert_eq!(
		transcribe(&server, &device, "").await.status,
		StatusCode::UNAUTHORIZED
	);

	device.create(&server, &server.code().await).await;
	let answer = transcribe(&server, &device, "Meng%0A%0A+Ba+Sing+Se+%0A").await;
	assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
	let asked = answer.body["text"].as_str().expect("text");
	assert!(asked.contains(RECORDING));
	assert!(!asked.contains("no_verbatim"));
	assert_eq!(asked.matches("name=\"keyterms\"").count(), 2);
	assert!(asked.contains("\r\n\r\nBa Sing Se\r\n"));
	assert_eq!(answer.body.as_object().expect("object").len(), 1);

	for names in [
		"%5BMeng%5D",
		"a+b+c+d+e+f",
		&"x".repeat(51),
		&"x%0A".repeat(101),
	] {
		let answer = transcribe(&server, &device, names).await;
		assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{names}");
	}
}

// spec: DIC#transcription
#[tokio::test]
async fn the_author_is_told_why_a_recording_cant_be_transcribed() {
	for (refusal, status) in [
		(StatusCode::UNAUTHORIZED, StatusCode::SERVICE_UNAVAILABLE),
		(StatusCode::BAD_REQUEST, StatusCode::UNPROCESSABLE_ENTITY),
		(StatusCode::INTERNAL_SERVER_ERROR, StatusCode::BAD_GATEWAY),
		(StatusCode::OK, StatusCode::BAD_GATEWAY),
	] {
		let service = Router::new().route(
			"/v1/speech-to-text",
			post(async move |_: String| (refusal, "{}")),
		);
		let server = Server::transcribing(service).await;
		let mut device = Device::new();
		device.create(&server, &server.code().await).await;
		let answer = transcribe(&server, &device, "").await;
		assert_eq!(answer.status, status, "{refusal}");
		assert!(!answer.body.as_str().expect("reason").is_empty());
	}
}

// spec: DIC#transcription
#[tokio::test]
async fn a_recording_too_large_to_transcribe_is_refused() {
	let server = Server::transcribing(Router::new()).await;
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let request = Request::post("/api/transcripts")
		.header(header::CONTENT_LENGTH, 1u64 << 30)
		.header(header::COOKIE, device.cookie.as_deref().expect("cookie"));
	let answer = server
		.send(request.body(Body::empty()).expect("request"))
		.await;
	assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

async fn send_sound(
	server: &Server,
	device: &Device,
	id: Uuid,
	sound: Vec<u8>,
	length: usize,
) -> StatusCode {
	let request = Request::put(format!("/api/recordings/{id}/sound"))
		.header(header::CONTENT_LENGTH, length)
		.header(header::COOKIE, device.cookie.as_deref().unwrap_or("none=0"));
	server
		.send(request.body(sound.into()).expect("request"))
		.await
		.status
}

async fn sound_of(server: &Server, device: &Device, id: Uuid) -> (StatusCode, Vec<u8>) {
	let request = Request::get(format!("/api/recordings/{id}/sound"))
		.header(header::COOKIE, device.cookie.as_deref().unwrap_or("none=0"));
	let request = request.body(Body::empty()).expect("request");
	let answer = server
		.routes
		.clone()
		.oneshot(request)
		.await
		.expect("answer");
	let status = answer.status();
	let sound = answer
		.into_body()
		.collect()
		.await
		.expect("sound")
		.to_bytes();
	(status, sound.to_vec())
}

// spec: DIC#recordings-in-an-account
#[tokio::test]
async fn recordings_are_kept_until_deleted_and_only_for_their_account() {
	let server = Server::new();
	let (mut one, mut other) = (Device::new(), Device::new());
	let id = Uuid::new_v4();
	let address = format!("/api/recordings/{id}");
	// More than one piece, and a bit.
	let sound: Vec<u8> = (0..11 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
	let length = sound.len();
	let refused = send_sound(&server, &one, id, sound.clone(), length).await;
	assert_eq!(refused, StatusCode::UNAUTHORIZED);

	one.create(&server, &server.code().await).await;
	other.create(&server, &server.code().await).await;
	let short = send_sound(&server, &one, id, sound.clone(), length + 1).await;
	assert_eq!(short, StatusCode::BAD_REQUEST);
	assert_eq!(sound_of(&server, &one, id).await.0, StatusCode::NOT_FOUND);
	let large = send_sound(&server, &one, id, Vec::new(), 1 << 31).await;
	assert_eq!(large, StatusCode::PAYLOAD_TOO_LARGE);

	let kept = send_sound(&server, &one, id, sound.clone(), length).await;
	assert_eq!(kept, StatusCode::NO_CONTENT);
	let bad = one.ask(&server, "PUT", &address, json!("words")).await;
	assert_eq!(bad.status, StatusCode::BAD_REQUEST);
	let about = json!({ "name": "", "at": 1, "type": "audio/webm" });
	let described = one.ask(&server, "PUT", &address, about.clone()).await;
	assert_eq!(described.status, StatusCode::OK, "{}", described.body);

	let listed = one.ask(&server, "GET", "/api/recordings", json!({})).await;
	assert_eq!(
		listed.body["recordings"],
		json!({ id.to_string(): described.body["version"] })
	);
	assert_eq!(
		one.ask(&server, "GET", &address, json!({})).await.body,
		about
	);
	assert_eq!(sound_of(&server, &one, id).await, (StatusCode::OK, sound));

	let theirs = other
		.ask(&server, "GET", "/api/recordings", json!({}))
		.await;
	assert_eq!(theirs.body["recordings"], json!({}));
	assert_eq!(sound_of(&server, &other, id).await.0, StatusCode::NOT_FOUND);

	one.ask(&server, "DELETE", &address, json!({})).await;
	let listed = one.ask(&server, "GET", "/api/recordings", json!({})).await;
	assert_eq!(listed.body["recordings"], json!({ id.to_string(): null }));
	assert_eq!(sound_of(&server, &one, id).await.0, StatusCode::NOT_FOUND);
	let again = one.ask(&server, "PUT", &address, about).await;
	assert_eq!(again.status, StatusCode::GONE);
	let again = send_sound(&server, &one, id, vec![1], 1).await;
	assert_eq!(again, StatusCode::GONE);
}

async fn model_file(
	server: &Server,
	device: &Device,
	path: &str,
	range: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
	let mut request = Request::get(format!("/api/models/{path}"))
		.header(header::ACCEPT_ENCODING, "gzip")
		.header(header::COOKIE, device.cookie.as_deref().unwrap_or("none=0"));
	if let Some(range) = range {
		request = request.header(header::RANGE, range);
	}
	let request = request.body(Body::empty()).expect("request");
	let answer = server
		.routes
		.clone()
		.oneshot(request)
		.await
		.expect("answer");
	let (status, headers) = (answer.status(), answer.headers().clone());
	let body = answer.into_body().collect().await.expect("body");
	(status, headers, body.to_bytes().to_vec())
}

// spec: DIC#recognition-in-the-browser
#[tokio::test]
async fn models_are_fetched_once_and_given_to_those_signed_in() {
	let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
	let asks = asked.clone();
	let source = Router::new().fallback(async move |address: axum::http::Uri| {
		asks.lock().expect("lock").push(address.path().to_owned());
		// So that it would be compressed if anything was.
		address.path().repeat(100)
	});
	let listener = TcpListener::bind("127.0.0.1:0").await.expect("port");
	let address = format!("http://{}", listener.local_addr().expect("address"));
	tokio::spawn(async move { axum::serve(listener, source).await });
	let sources = Sources {
		hugging_face: Url::parse(&address).expect("address"),
		github: Url::parse(&address).expect("address"),
	};

	let server = Server::new();
	let mut device = Device::new();
	let refused = device.ask(&server, "GET", "/api/models", json!({})).await;
	assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
	device.create(&server, &server.code().await).await;
	let none = device.ask(&server, "GET", "/api/models", json!({})).await;
	assert_eq!(none.body, json!([]));

	server
		.accounts
		.fetch_models(&sources)
		.await
		.expect("models");
	let first = asked.lock().expect("lock").len();
	server
		.accounts
		.fetch_models(&sources)
		.await
		.expect("models");
	assert_eq!(asked.lock().expect("lock").len(), first);
	let released = "/passcod/ashling/releases/download/odesa-1-mini-onnx-1/lm.model.onnx.data";
	assert!(asked.lock().expect("lock").iter().any(|a| a == released));

	let offered = device.ask(&server, "GET", "/api/models", json!({})).await;
	assert_eq!(offered.body.as_array().expect("models").len(), 6);
	let model = &offered.body[0];
	let folder = format!(
		"{}/{}",
		model["name"].as_str().expect("name"),
		model["version"].as_str().expect("version")
	);
	let path = format!("{folder}/lm/model.onnx.data");
	let (status, headers, whole) = model_file(&server, &device, &path, None).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(headers[header::CONTENT_LENGTH], whole.len().to_string());
	assert!(whole.ends_with(b"/lm/model.onnx.data"));
	let files = model["files"].as_array().expect("files");
	assert!(files.contains(&json!({ "name": "lm/model.onnx.data", "size": whole.len() })));

	let (status, headers, rest) = model_file(&server, &device, &path, Some("bytes=10-")).await;
	assert_eq!(status, StatusCode::PARTIAL_CONTENT);
	assert_eq!(rest, whole[10..]);
	let range = format!("bytes 10-{}/{}", whole.len() - 1, whole.len());
	assert_eq!(headers[header::CONTENT_RANGE], range);
	let beyond = format!("bytes={}-", whole.len());
	let (status, ..) = model_file(&server, &device, &path, Some(&beyond)).await;
	assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);

	for other in [
		format!("{folder}/README.md"),
		format!("{folder}/..%2F..%2F..%2Faccounts"),
		"qwen3-asr-0.6b/other/LICENSE".to_owned(),
	] {
		let (status, ..) = model_file(&server, &device, &other, None).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{other}");
	}
	for model in offered.body.as_array().expect("models") {
		let files = model["files"].as_array().expect("files");
		assert!(files.iter().any(|file| file["name"] == "LICENSE"));
	}
	let nobody = Device::new();
	let (status, ..) = model_file(&server, &nobody, &path, None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Takes any sentence with a question mark for a note, and fails when it sees the word "fail".
struct Asking;

impl Sort for Asking {
	fn sort(
		&self,
		passages: Vec<Passage>,
	) -> BoxFuture<'_, Result<Vec<Option<AsideKind>>, String>> {
		Box::pin(async move {
			let mut kinds = Vec::new();
			for Passage { shown, sentences } in passages {
				assert!(sentences.len() <= 12);
				if shown.contains("fail") {
					return Err("failed".into());
				}
				for i in sentences {
					let number = format!("[{i}] ");
					let said = shown.lines().find_map(|line| line.strip_prefix(&number));
					let asks = said.expect("sentence").contains('?');
					kinds.push(asks.then_some(AsideKind::Note));
				}
			}
			Ok(kinds)
		})
	}
}

// spec: DIC#what-isnt-the-text
#[tokio::test]
async fn what_isnt_the_text_is_found_for_the_first_account_only() {
	let mut server = Server::new();
	server.routes = ashling_server::routes(
		Path::new("nowhere"),
		Some(server.accounts.clone()),
		Helpers {
			sorter: Some(Sorter::new(Asking)),
			..Helpers::default()
		},
	);
	let address = "/api/asides";
	let (mut one, mut other) = (Device::new(), Device::new());
	let said = json!({ "transcript": format!("{} É? Yes.", "No. ".repeat(20)) });
	let refused = one.ask(&server, "POST", address, said.clone()).await;
	assert_eq!(refused.status, StatusCode::UNAUTHORIZED);

	one.create(&server, &server.code().await).await;
	tokio::time::sleep(std::time::Duration::from_millis(5)).await;
	other.create(&server, &server.code().await).await;
	let refused = other.ask(&server, "POST", address, said.clone()).await;
	assert_eq!(refused.status, StatusCode::NOT_FOUND);

	let found = one.ask(&server, "POST", address, said).await;
	let marks = json!([{ "from": 81, "to": 83, "kind": "note" }]);
	assert_eq!(found.body["marks"], marks);
	let more = json!({ "before": "What? ".repeat(9), "transcript": "No. Why?" });
	let found = one.ask(&server, "POST", address, more).await;
	let marks = json!([{ "from": 4, "to": 8, "kind": "note" }]);
	assert_eq!(found.body["marks"], marks);
	let nothing = one.ask(&server, "POST", address, json!({ "transcript": " " }));
	assert_eq!(nothing.await.body["marks"], json!([]));
	let failed = one.ask(
		&server,
		"POST",
		address,
		json!({ "transcript": "To fail." }),
	);
	assert_eq!(failed.await.status, StatusCode::BAD_GATEWAY);
}

/// Hears each byte of sound as a letter, and settles on it when told to.
async fn hears(
	headers: HeaderMap,
	RawQuery(query): RawQuery,
	upgrade: WebSocketUpgrade,
) -> axum::response::Response {
	assert_eq!(headers["xi-api-key"], "the key");
	let query = query.expect("query");
	assert!(
		query.contains("model_id=scribe_v3_live&audio_format=pcm_16000"),
		"{query}"
	);
	assert!(query.contains("keyterms=Ba+Sing+Se"), "{query}");
	upgrade.on_upgrade(async |mut socket| {
		let mut heard = String::new();
		while let Some(Ok(ws::Message::Text(said))) = socket.next().await {
			let said: Value = serde_json::from_str(&said).expect("JSON");
			let sound = said["audio_base_64"].as_str().expect("sound");
			let sound = data_encoding::BASE64
				.decode(sound.as_bytes())
				.expect("base64");
			assert_eq!(said["sample_rate"], 16000);
			if sound.contains(&b'!') {
				let refusal = json!({ "message_type": "quota_exceeded", "error": "secret" });
				let _ = socket.send(refusal.to_string().into()).await;
				return;
			}
			heard.push_str(std::str::from_utf8(&sound).expect("letters"));
			let settled = said["commit"] == true;
			let kind = if settled {
				"committed_transcript"
			} else {
				"partial_transcript"
			};
			let answer = json!({ "message_type": kind, "text": heard }).to_string();
			socket.send(answer.into()).await.expect("sent");
			if settled {
				heard.clear();
			}
		}
	})
}

// spec: DIC#writing-while-recording
#[tokio::test]
async fn sound_is_heard_as_it_is_made() {
	let service = Router::new().route("/v1/speech-to-text/realtime", any(hears));
	let server = Server::transcribing(service).await;
	let mut device = Device::new();
	device.create(&server, &server.code().await).await;
	let listener = TcpListener::bind("127.0.0.1:0").await.expect("port");
	let address = listener.local_addr().expect("address");
	let routes = server.routes.clone();
	tokio::spawn(async move { axum::serve(listener, routes).await });

	let connect = async |rate: u32, cookie: Option<&str>, site: &str| {
		let address =
			format!("ws://{address}/api/transcripts/live?rate={rate}&names=Meng%0ABa+Sing+Se");
		let mut request = address.into_client_request().expect("request");
		request
			.headers_mut()
			.insert("sec-fetch-site", site.parse().expect("site"));
		if let Some(cookie) = cookie {
			request
				.headers_mut()
				.insert(header::COOKIE, cookie.parse().expect("cookie"));
		}
		tokio_tungstenite::connect_async(request).await
	};
	let cookie = device.cookie.as_deref();
	for (rate, cookie, site, status) in [
		(16000, None, "same-origin", StatusCode::UNAUTHORIZED),
		(16000, cookie, "cross-site", StatusCode::FORBIDDEN),
		(12345, cookie, "same-origin", StatusCode::BAD_REQUEST),
	] {
		let refused = connect(rate, cookie, site).await.expect_err("refused");
		let tungstenite::Error::Http(refused) = refused else {
			panic!("{refused}");
		};
		assert_eq!(refused.status(), status);
	}

	let (mut socket, _) = connect(16000, cookie, "same-origin")
		.await
		.expect("connected");
	let mut hear = async |say: Message| {
		socket.send(say).await.expect("sent");
		match socket.next().await.expect("an answer").expect("an answer") {
			Message::Text(text) => serde_json::from_str(&text).expect("JSON"),
			Message::Close(Some(why)) => json!(u16::from(why.code)),
			other => panic!("{other}"),
		}
	};
	let sound = |sound: &'static str| Message::Binary(sound.as_bytes().into());
	assert_eq!(
		hear(sound("he")).await,
		json!({ "heard": "he", "settled": false })
	);
	assert_eq!(
		hear(sound("llo")).await,
		json!({ "heard": "hello", "settled": false })
	);
	let settle = hear(Message::Text("settle".into())).await;
	assert_eq!(settle, json!({ "heard": "hello", "settled": true }));
	assert_eq!(
		hear(sound("yes")).await,
		json!({ "heard": "yes", "settled": false })
	);
	assert_eq!(hear(sound("!")).await, json!(4000));
}
