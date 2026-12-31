//! Creating accounts and signing in to them.

use std::{
	collections::{BTreeMap, HashMap},
	sync::{Arc, Mutex, MutexGuard, PoisonError},
	time::{Duration, Instant},
};

use axum::{
	Json, Router,
	extract::{DefaultBodyLimit, Path, Request, State},
	http::{HeaderName, StatusCode, header},
	middleware::{self, Next},
	response::{IntoResponse, Response},
	routing::{get, patch, post},
};
use axum_extra::extract::CookieJar;
use chrono::NaiveDate;
use data_encoding::{BASE32_NOPAD, BASE64URL_NOPAD};
use object_store::ObjectStore;
use serde::{Deserialize, Serialize};
use tracing::{error, info};
use webauthn_rs::prelude::{
	CreationChallengeResponse, CredentialID, DiscoverableAuthentication, Passkey,
	PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential,
	RequestChallengeResponse, Url, Uuid, Webauthn, WebauthnBuilder, WebauthnError, WebauthnResult,
};
use webauthn_rs_proto::ResidentKeyRequirement;

use crate::{
	Helpers, asides,
	documents::{self, Shelves},
	models, recordings,
	records::{Account, Invite, KeptPasskey, KeptSession, Records, hash, now},
	transcripts, upkeep,
};

const COOKIE: &str = "__Host-session";
const SESSION: Duration = Duration::from_secs(180 * 24 * 60 * 60);
const CEREMONY: Duration = Duration::from_secs(5 * 60);
/// Enough for anyone real, and little enough memory if someone asks for far too many.
const MOST_CEREMONIES: usize = 10_000;
/// The most characters in a passkey's name.
const LONGEST_NAME: usize = 100;
/// The most characters in a setting or its value.
const LONGEST_SETTING: usize = 50;
const MOST_SETTINGS: usize = 50;
/// How many times to try a change again when something else changed the account meanwhile.
const TRIES: usize = 5;

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
	mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The accounts a server keeps.
#[derive(Clone)]
pub struct Accounts(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
	pub(crate) records: Records,
	webauthn: Webauthn,
	origin: Url,
	ceremonies: Mutex<HashMap<String, (Instant, Ceremony)>>,
	pub(crate) shelves: Shelves,
	/// Accounts as last read or changed. Only this server changes them, so they stay right.
	known: Mutex<HashMap<Uuid, Account>>,
	/// The last day this server knows upkeep was finished on.
	pub(crate) upkept: Mutex<Option<NaiveDate>>,
}

/// A request to make or use a passkey that the browser has yet to answer.
enum Ceremony {
	Create {
		invite: String,
		account: Uuid,
		state: PasskeyRegistration,
	},
	Add {
		account: Uuid,
		state: PasskeyRegistration,
	},
	SignIn(DiscoverableAuthentication),
}

/// Why a request was turned down, in words for the author.
#[derive(Debug)]
pub(crate) struct Refused(pub(crate) StatusCode, pub(crate) &'static str);

impl IntoResponse for Refused {
	fn into_response(self) -> Response {
		(self.0, self.1).into_response()
	}
}

impl From<object_store::Error> for Refused {
	fn from(error: object_store::Error) -> Self {
		error!("storage: {error}");
		Self(
			StatusCode::INTERNAL_SERVER_ERROR,
			"The server couldn't reach its storage. Try again in a moment.",
		)
	}
}

impl From<WebauthnError> for Refused {
	fn from(error: WebauthnError) -> Self {
		info!("passkey refused: {error}");
		Self(StatusCode::FORBIDDEN, "That passkey couldn't be checked.")
	}
}

const NO_INVITE: Refused = Refused(
	StatusCode::FORBIDDEN,
	"That invite code isn't valid, or was already used.",
);
const NO_ACCOUNT: Refused = Refused(StatusCode::FORBIDDEN, "That passkey has no account here.");
const SIGNED_OUT: Refused = Refused(StatusCode::UNAUTHORIZED, "You're signed out.");
const TOO_LATE: Refused = Refused(StatusCode::GONE, "That took too long. Try again.");
const BUSY: Refused = Refused(
	StatusCode::CONFLICT,
	"The account is being changed from somewhere else. Try again.",
);

impl Accounts {
	/// `origin` is where browsers reach the server, which passkeys are tied to for good.
	pub fn new(store: Arc<dyn ObjectStore>, origin: Url) -> WebauthnResult<Self> {
		let host = origin.host_str().ok_or(WebauthnError::InvalidRPOrigin)?;
		let webauthn = WebauthnBuilder::new(host, &origin)?
			.rp_name("Ashling")
			.timeout(CEREMONY)
			.build()?;
		Ok(Self(Arc::new(Inner {
			records: Records::new(store),
			webauthn,
			origin,
			ceremonies: Mutex::default(),
			shelves: Shelves::default(),
			known: Mutex::default(),
			upkept: Mutex::default(),
		})))
	}

	/// Makes an invite, and returns the link to give someone.
	// spec: ACC#invites
	pub async fn invite(&self) -> Result<String, object_store::Error> {
		let code = BASE32_NOPAD.encode(&random::<16>()).to_lowercase();
		let hash = hash(&code);
		self.0.records.create_invite(&hash, &Invite::new()).await?;
		self.0.records.check_conflicts(&hash).await?;
		let mut link = self.0.origin.clone();
		link.set_path("/write/");
		link.set_fragment(Some(&format!("invite/{code}")));
		Ok(link.into())
	}

	/// Ends what would otherwise go on for as long as a browser listens.
	pub fn close(&self) {
		self.0.shelves.close();
	}

	pub(crate) fn routes(self, helpers: Helpers) -> Router {
		Router::new()
			.route("/account", get(show).patch(set_defaults))
			.route("/accounts", post(start_creating))
			.route("/accounts/finish", post(finish_creating))
			.route("/session", post(start_signing_in).delete(sign_out))
			.route("/session/finish", post(finish_signing_in))
			.route("/passkeys", post(start_adding))
			.route("/passkeys/finish", post(finish_adding))
			.route("/passkeys/{id}", patch(rename).delete(remove))
			.layer(DefaultBodyLimit::max(64 * 1024))
			.merge(documents::routes())
			.merge(upkeep::routes())
			.merge(models::routes())
			.merge(recordings::routes())
			.merge(transcripts::routes(helpers.transcriber))
			.merge(asides::routes(helpers.sorter))
			.layer(middleware::from_fn_with_state(self.clone(), same_site_only))
			.with_state(self)
	}

	fn begin(&self, ceremony: Ceremony) -> String {
		let id = secret();
		let mut ceremonies = self.ceremonies();
		ceremonies.retain(|_, (began, _)| began.elapsed() < CEREMONY);
		if ceremonies.len() >= MOST_CEREMONIES {
			let oldest = ceremonies.iter().min_by_key(|(_, (began, _))| *began);
			if let Some(oldest) = oldest.map(|(id, _)| id.clone()) {
				ceremonies.remove(&oldest);
			}
		}
		ceremonies.insert(id.clone(), (Instant::now(), ceremony));
		id
	}

	// spec: ACC#passkeys
	fn end(&self, id: &str) -> Result<Ceremony, Refused> {
		match self.ceremonies().remove(id) {
			Some((began, ceremony)) if began.elapsed() < CEREMONY => Ok(ceremony),
			_ => Err(TOO_LATE),
		}
	}

	fn ceremonies(&self) -> MutexGuard<'_, HashMap<String, (Instant, Ceremony)>> {
		locked(&self.0.ceremonies)
	}

	fn start_passkey(
		&self,
		account: Uuid,
		has: Option<Vec<CredentialID>>,
	) -> Result<(CreationChallengeResponse, PasskeyRegistration), Refused> {
		// All a device shows when it holds passkeys for several accounts.
		let name = format!("Ashling {}", &account.simple().to_string()[..4]);
		let (mut options, state) = self
			.0
			.webauthn
			.start_passkey_registration(account, &name, &name, has)?;
		// Only a passkey the device can find by itself says which account it's for.
		if let Some(selection) = &mut options.public_key.authenticator_selection {
			selection.resident_key = Some(ResidentKeyRequirement::Required);
			selection.require_resident_key = true;
		}
		Ok((options, state))
	}

	/// Changes an account, starting again from what it has become if something else changed it.
	async fn change<T>(
		&self,
		id: Uuid,
		missing: Refused,
		mut change: impl FnMut(&mut Account) -> Result<T, Refused>,
	) -> Result<(Account, T), Refused> {
		for _ in 0..TRIES {
			let Some(mut read) = self.0.records.account(id).await? else {
				return Err(missing);
			};
			let outcome = change(&mut read.record)?;
			if let Some(kept) = self.0.records.replace_account(id, read).await? {
				self.know(id, &kept.record);
				return Ok((kept.record, outcome));
			}
		}
		Err(BUSY)
	}

	pub(crate) async fn signed_in(&self, jar: &CookieJar) -> Result<(Session, Account), Refused> {
		let session = Session::from(jar).ok_or(SIGNED_OUT)?;
		let known = locked(&self.0.known).get(&session.account).cloned();
		if let Some(account) = known
			&& session.kept(&account).is_ok()
		{
			return Ok((session, account));
		}
		let read = self.0.records.account(session.account).await?;
		let account = read.ok_or(SIGNED_OUT)?.record;
		session.kept(&account)?;
		self.know(session.account, &account);
		Ok((session, account))
	}

	fn know(&self, id: Uuid, account: &Account) {
		locked(&self.0.known).insert(id, account.clone());
	}
}

/// What the cookie holds: which account, and a secret that shows it's signed in.
pub(crate) struct Session {
	pub(crate) account: Uuid,
	secret: String,
}

impl Session {
	fn from(jar: &CookieJar) -> Option<Self> {
		let (account, secret) = jar.get(COOKIE)?.value().split_once('.')?;
		Some(Self {
			account: account.parse().ok()?,
			secret: secret.to_owned(),
		})
	}

	fn begin(id: Uuid, account: &mut Account, passkey: &str) -> Self {
		account.sessions.retain(current);
		let session = Self {
			account: id,
			secret: secret(),
		};
		account.sessions.push(KeptSession {
			hash: hash(&session.secret),
			passkey: passkey.to_owned(),
			began: now(),
		});
		session
	}

	fn kept<'a>(&self, account: &'a Account) -> Result<&'a KeptSession, Refused> {
		let hash = hash(&self.secret);
		account
			.sessions
			.iter()
			.find(|kept| kept.hash == hash && current(kept))
			.ok_or(SIGNED_OUT)
	}

	// spec: ACC#sessions
	fn cookie(&self) -> [(HeaderName, String); 1] {
		cookie(
			&format!("{}.{}", self.account, self.secret),
			SESSION.as_secs(),
		)
	}
}

fn cookie(value: &str, seconds: u64) -> [(HeaderName, String); 1] {
	[(
		header::SET_COOKIE,
		format!("{COOKIE}={value}; Path=/; Max-Age={seconds}; Secure; HttpOnly; SameSite=Strict"),
	)]
}

fn current(session: &KeptSession) -> bool {
	now().saturating_sub(session.began) < SESSION.as_millis() as u64
}

fn random<const N: usize>() -> [u8; N] {
	let mut bytes = [0; N];
	getrandom::fill(&mut bytes).expect("the system has randomness");
	bytes
}

fn secret() -> String {
	BASE64URL_NOPAD.encode(&random::<32>())
}

fn identifier(passkey: &Passkey) -> String {
	BASE64URL_NOPAD.encode(passkey.cred_id())
}

#[derive(Serialize)]
struct Shown {
	id: Uuid,
	passkeys: Vec<ShownPasskey>,
	style: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct ShownPasskey {
	id: String,
	name: String,
	added: u64,
	used: u64,
	here: bool,
}

// spec: ACC#passkeys
fn shown(session: &Session, account: &Account) -> Result<Json<Shown>, Refused> {
	let here = &session.kept(account)?.passkey;
	Ok(Json(Shown {
		id: session.account,
		passkeys: account
			.passkeys
			.iter()
			.map(|passkey| {
				let id = identifier(&passkey.key);
				ShownPasskey {
					here: id == *here,
					id,
					name: passkey.name.clone(),
					added: passkey.added,
					used: passkey.used,
				}
			})
			.collect(),
		style: account.style.clone(),
	}))
}

#[derive(Serialize)]
struct Started<T> {
	ceremony: String,
	options: T,
}

#[derive(Deserialize)]
struct Finished<T> {
	ceremony: String,
	credential: T,
}

// spec: ACC#sessions
async fn same_site_only(
	State(accounts): State<Accounts>,
	request: Request,
	next: Next,
) -> Response {
	let headers = request.headers();
	let fine = if let Some(site) = headers.get("sec-fetch-site") {
		site == "same-origin"
	} else if let Some(origin) = headers.get(header::ORIGIN) {
		origin.as_bytes() == accounts.0.origin.origin().ascii_serialization().as_bytes()
	} else {
		true
	};
	if !fine {
		return StatusCode::FORBIDDEN.into_response();
	}
	let mut response = next.run(request).await;
	response.headers_mut().insert(
		header::CACHE_CONTROL,
		header::HeaderValue::from_static("no-store"),
	);
	response
}

async fn show(State(accounts): State<Accounts>, jar: CookieJar) -> Result<Json<Shown>, Refused> {
	let (session, account) = accounts.signed_in(&jar).await?;
	shown(&session, &account)
}

#[derive(Deserialize)]
struct Defaults {
	/// What to change, to nothing for what is no longer chosen.
	style: BTreeMap<String, Option<String>>,
}

// spec: ACC#defaults
async fn set_defaults(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Json(Defaults { style }): Json<Defaults>,
) -> Result<Json<Shown>, Refused> {
	const TOO_MUCH: Refused = Refused(StatusCode::BAD_REQUEST, "That's too much to keep.");
	let long = |s: &String| s.chars().count() > LONGEST_SETTING;
	if style
		.iter()
		.any(|(k, v)| long(k) || v.as_ref().is_some_and(long))
	{
		return Err(TOO_MUCH);
	}
	let session = Session::from(&jar).ok_or(SIGNED_OUT)?;
	let (account, ()) = accounts
		.change(session.account, SIGNED_OUT, |account| {
			session.kept(account)?;
			for (setting, value) in &style {
				match value {
					Some(value) => account.style.insert(setting.clone(), value.clone()),
					None => account.style.remove(setting),
				};
			}
			if account.style.len() > MOST_SETTINGS {
				return Err(TOO_MUCH);
			}
			Ok(())
		})
		.await?;
	shown(&session, &account)
}

#[derive(Deserialize)]
struct Invited {
	invite: String,
}

async fn start_creating(
	State(accounts): State<Accounts>,
	Json(Invited { invite }): Json<Invited>,
) -> Result<Json<Started<CreationChallengeResponse>>, Refused> {
	let invite = hash(&invite.trim().to_lowercase());
	let read = accounts.0.records.invite(&invite).await?;
	if read.is_none_or(|read| read.record.account.is_some()) {
		return Err(NO_INVITE);
	}
	let account = Uuid::from_bytes(random());
	let (options, state) = accounts.start_passkey(account, None)?;
	Ok(Json(Started {
		ceremony: accounts.begin(Ceremony::Create {
			invite,
			account,
			state,
		}),
		options,
	}))
}

async fn finish_creating(
	State(accounts): State<Accounts>,
	Json(finished): Json<Finished<RegisterPublicKeyCredential>>,
) -> Result<impl IntoResponse, Refused> {
	let Ceremony::Create {
		invite,
		account: id,
		state,
	} = accounts.end(&finished.ceremony)?
	else {
		return Err(TOO_LATE);
	};
	let key = accounts
		.0
		.webauthn
		.finish_passkey_registration(&finished.credential, &state)?;
	let passkey = identifier(&key);
	let mut account = Account::new(key);
	let session = Session::begin(id, &mut account, &passkey);

	// spec: ACC#invites
	let records = &accounts.0.records;
	let mut read = records.invite(&invite).await?.ok_or(NO_INVITE)?;
	if read.record.account.replace(id).is_some() {
		return Err(NO_INVITE);
	}
	let mut used = records
		.replace_invite(&invite, read)
		.await?
		.ok_or(NO_INVITE)?;
	if let Err(error) = records.create_account(id, &account).await {
		used.record.account = None;
		if let Err(error) = records.replace_invite(&invite, used).await {
			error!("an invite was used up without making an account: {error}");
		}
		return Err(error.into());
	}
	info!("account created");
	Ok((session.cookie(), shown(&session, &account)?))
}

async fn start_signing_in(
	State(accounts): State<Accounts>,
) -> Result<Json<Started<RequestChallengeResponse>>, Refused> {
	let (mut options, state) = accounts.0.webauthn.start_discoverable_authentication()?;
	// The library means these for filling in a form. Here the author presses a button.
	options.mediation = None;
	Ok(Json(Started {
		ceremony: accounts.begin(Ceremony::SignIn(state)),
		options,
	}))
}

async fn finish_signing_in(
	State(accounts): State<Accounts>,
	Json(finished): Json<Finished<PublicKeyCredential>>,
) -> Result<impl IntoResponse, Refused> {
	let Ceremony::SignIn(state) = accounts.end(&finished.ceremony)? else {
		return Err(TOO_LATE);
	};
	let webauthn = &accounts.0.webauthn;
	let (id, credential) = webauthn.identify_discoverable_authentication(&finished.credential)?;
	let account = accounts.0.records.account(id).await?.ok_or(NO_ACCOUNT)?;
	let passkey = account
		.record
		.passkeys
		.iter()
		.find(|passkey| passkey.key.cred_id().as_slice() == credential)
		.ok_or(NO_ACCOUNT)?;
	let result = webauthn.finish_discoverable_authentication_v2(
		&finished.credential,
		state,
		&passkey.key,
	)?;

	let (account, session) = accounts
		.change(id, NO_ACCOUNT, |account| {
			let passkey = account
				.passkeys
				.iter_mut()
				.find(|passkey| passkey.key.cred_id().as_slice() == credential)
				.ok_or(NO_ACCOUNT)?;
			passkey.key.update_credential(&result);
			passkey.used = now();
			let passkey = identifier(&passkey.key);
			Ok(Session::begin(id, account, &passkey))
		})
		.await?;
	Ok((session.cookie(), shown(&session, &account)?))
}

// spec: ACC#sessions
async fn sign_out(
	State(accounts): State<Accounts>,
	jar: CookieJar,
) -> Result<impl IntoResponse, Refused> {
	if let Some(session) = Session::from(&jar) {
		let hash = hash(&session.secret);
		let ended = accounts
			.change(session.account, SIGNED_OUT, |account| {
				session.kept(account)?;
				account.sessions.retain(|kept| kept.hash != hash);
				Ok(())
			})
			.await;
		match ended {
			Ok(_) | Err(Refused(StatusCode::UNAUTHORIZED, _)) => {}
			Err(refused) => return Err(refused),
		}
	}
	Ok((cookie("", 0), StatusCode::NO_CONTENT))
}

async fn start_adding(
	State(accounts): State<Accounts>,
	jar: CookieJar,
) -> Result<Json<Started<CreationChallengeResponse>>, Refused> {
	let (session, account) = accounts.signed_in(&jar).await?;
	let has = account.passkeys.iter().map(|p| p.key.cred_id().clone());
	let (options, state) = accounts.start_passkey(session.account, Some(has.collect()))?;
	Ok(Json(Started {
		ceremony: accounts.begin(Ceremony::Add {
			account: session.account,
			state,
		}),
		options,
	}))
}

async fn finish_adding(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Json(finished): Json<Finished<RegisterPublicKeyCredential>>,
) -> Result<Json<Shown>, Refused> {
	let session = Session::from(&jar).ok_or(SIGNED_OUT)?;
	let state = match accounts.end(&finished.ceremony)? {
		Ceremony::Add { account, state } if account == session.account => state,
		_ => return Err(TOO_LATE),
	};
	let key = accounts
		.0
		.webauthn
		.finish_passkey_registration(&finished.credential, &state)?;
	let (account, ()) = accounts
		.change(session.account, SIGNED_OUT, |account| {
			session.kept(account)?;
			account.passkeys.push(KeptPasskey::new(key.clone()));
			Ok(())
		})
		.await?;
	shown(&session, &account)
}

#[derive(Deserialize)]
struct Renamed {
	name: String,
}

// spec: ACC#passkeys
async fn rename(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<String>,
	Json(Renamed { name }): Json<Renamed>,
) -> Result<Json<Shown>, Refused> {
	let name = name.trim();
	if name.chars().count() > LONGEST_NAME {
		return Err(Refused(StatusCode::BAD_REQUEST, "That name is too long."));
	}
	let session = Session::from(&jar).ok_or(SIGNED_OUT)?;
	let (account, ()) = accounts
		.change(session.account, SIGNED_OUT, |account| {
			session.kept(account)?;
			let mut passkeys = account.passkeys.iter_mut();
			let passkey = passkeys.find(|kept| identifier(&kept.key) == id);
			let passkey = passkey.ok_or(Refused(
				StatusCode::NOT_FOUND,
				"That passkey was already removed.",
			))?;
			name.clone_into(&mut passkey.name);
			Ok(())
		})
		.await?;
	shown(&session, &account)
}

// spec: ACC#passkeys
async fn remove(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<String>,
) -> Result<StatusCode, Refused> {
	let session = Session::from(&jar).ok_or(SIGNED_OUT)?;
	accounts
		.change(session.account, SIGNED_OUT, |account| {
			session.kept(account)?;
			if account
				.passkeys
				.iter()
				.all(|kept| identifier(&kept.key) == id)
			{
				return Err(Refused(
					StatusCode::CONFLICT,
					"An account's last passkey can't be removed.",
				));
			}
			account.passkeys.retain(|kept| identifier(&kept.key) != id);
			account.sessions.retain(|kept| kept.passkey != id);
			Ok(())
		})
		.await?;
	Ok(StatusCode::NO_CONTENT)
}
