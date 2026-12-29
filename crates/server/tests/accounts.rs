use std::{path::Path, sync::Arc};

use ashling_server::Accounts;
use axum::{
	Router,
	body::Body,
	http::{Request, StatusCode, header},
};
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
use tower::ServiceExt;
use webauthn_rs::prelude::Url;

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
			routes: ashling_server::routes(Path::new("nowhere"), Some(accounts.clone())),
			accounts,
		}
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
