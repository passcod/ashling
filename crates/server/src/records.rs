//! What is kept about invites and accounts.

use std::{
	collections::{BTreeMap, HashMap},
	sync::Arc,
	time::{SystemTime, UNIX_EPOCH},
};

use axum::body::Bytes;
use chrono::{DateTime, NaiveDate, Utc};
use data_encoding::HEXLOWER;
use futures_util::TryStreamExt as _;
use object_store::{
	Error, GetOptions, GetRange, GetResult, ObjectStore, ObjectStoreExt as _, PutMode, PutOptions,
	UpdateVersion, WriteMultipart, path::Path,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest as _, Sha256};
use tracing::warn;
use webauthn_rs::prelude::{Passkey, Uuid};

const VERSION: u32 = 1;
const UPKEEP: &str = "upkeep";

// spec: ACC#what-is-kept
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invite {
	version: u32,
	pub created: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub account: Option<Uuid>,
}

impl Invite {
	pub fn new() -> Self {
		Self {
			version: VERSION,
			created: now(),
			account: None,
		}
	}
}

// spec: ACC#what-is-kept
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
	version: u32,
	pub created: u64,
	pub passkeys: Vec<KeptPasskey>,
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub style: BTreeMap<String, String>,
	pub sessions: Vec<KeptSession>,
}

impl Account {
	pub fn new(key: Passkey) -> Self {
		Self {
			version: VERSION,
			created: now(),
			passkeys: vec![KeptPasskey::new(key)],
			style: BTreeMap::new(),
			sessions: Vec::new(),
		}
	}
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeptPasskey {
	pub key: Passkey,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub name: String,
	pub added: u64,
	pub used: u64,
}

impl KeptPasskey {
	pub fn new(key: Passkey) -> Self {
		let now = now();
		Self {
			key,
			name: String::new(),
			added: now,
			used: now,
		}
	}
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeptSession {
	pub hash: String,
	pub passkey: String,
	pub began: u64,
}

/// What a recording is kept as.
// spec: DIC#recordings-in-an-account
#[derive(Debug, Clone, Copy)]
pub enum Piece {
	Sound,
	About,
	Removed,
}

pub fn now() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |since| since.as_millis() as u64)
}

pub fn hash(secret: &str) -> String {
	HEXLOWER.encode(&Sha256::digest(secret))
}

/// Where a document or its backups are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
	pub account: Uuid,
	pub document: Uuid,
}

/// A document as listed, without what's in it.
pub struct Listed {
	pub version: String,
	pub changed: DateTime<Utc>,
}

/// When backups of a document were made, by the day they're for.
pub type Backups = BTreeMap<NaiveDate, DateTime<Utc>>;

/// A record as it was read, which can only be replaced if it's still like that.
pub struct Read<T> {
	pub record: T,
	version: UpdateVersion,
}

#[derive(Debug, Clone)]
pub struct Records(Arc<dyn ObjectStore>);

impl Records {
	pub fn new(store: Arc<dyn ObjectStore>) -> Self {
		Self(store)
	}

	pub async fn invite(&self, hash: &str) -> Result<Option<Read<Invite>>, Error> {
		self.read(&invite_path(hash)).await
	}

	pub async fn create_invite(&self, hash: &str, invite: &Invite) -> Result<(), Error> {
		self.write(&invite_path(hash), invite, PutMode::Create)
			.await?;
		Ok(())
	}

	/// Fails unless the storage refuses conflicting changes, which everything here relies on.
	// spec: ACC#what-is-kept
	pub async fn check_conflicts(&self, hash: &str) -> Result<(), Error> {
		let (one, two) = (self.invite(hash).await?, self.invite(hash).await?);
		if let (Some(mut one), Some(two)) = (one, two) {
			one.record.created += 1;
			let first = self.replace_invite(hash, one).await?;
			let second = self.replace_invite(hash, two).await?;
			if first.is_some() && second.is_none() {
				return Ok(());
			}
		}
		Err(Error::Generic {
			store: "records",
			source: "the storage doesn't refuse conflicting changes".into(),
		})
	}

	/// Returns nothing if it wasn't replaced, because it changed since it was read.
	pub async fn replace_invite(
		&self,
		hash: &str,
		read: Read<Invite>,
	) -> Result<Option<Read<Invite>>, Error> {
		self.replace(&invite_path(hash), read).await
	}

	pub async fn account(&self, id: Uuid) -> Result<Option<Read<Account>>, Error> {
		self.read(&account_path(id)).await
	}

	/// The account that was created before any other.
	pub async fn first_account(&self) -> Result<Option<Uuid>, Error> {
		let mut found = self.0.list(Some(&Path::from("accounts")));
		let mut first = None;
		while let Some(object) = found.try_next().await? {
			let id = object.location.filename().and_then(|id| id.parse().ok());
			let Some(id) = id else { continue };
			if let Some(account) = self.account(id).await? {
				let created = (account.record.created, id);
				first = first.min(Some(created)).or(Some(created));
			}
		}
		Ok(first.map(|(_, id)| id))
	}

	pub async fn create_account(&self, id: Uuid, account: &Account) -> Result<(), Error> {
		self.write(&account_path(id), account, PutMode::Create)
			.await?;
		Ok(())
	}

	pub async fn replace_account(
		&self,
		id: Uuid,
		read: Read<Account>,
	) -> Result<Option<Read<Account>>, Error> {
		self.replace(&account_path(id), read).await
	}

	/// The version of every document in an account.
	pub async fn documents(&self, account: Uuid) -> Result<HashMap<Uuid, String>, Error> {
		let folder = Path::from_iter(["documents", &account.to_string()]);
		let mut found = self.0.list(Some(&folder));
		let mut documents = HashMap::new();
		while let Some(object) = found.try_next().await? {
			let id = object.location.filename().and_then(|id| id.parse().ok());
			if let (Some(id), Some(version)) = (id, object.e_tag) {
				documents.insert(id, quoted(&version));
			}
		}
		Ok(documents)
	}

	pub async fn document(
		&self,
		account: Uuid,
		id: Uuid,
	) -> Result<Option<(String, Bytes)>, Error> {
		let found = match self.0.get(&document_path(account, id)).await {
			Ok(found) => found,
			Err(Error::NotFound { .. }) => return Ok(None),
			Err(error) => return Err(error),
		};
		let version = found.meta.e_tag.clone().ok_or_else(unversioned)?;
		Ok(Some((quoted(&version), found.bytes().await?)))
	}

	/// Returns the new version, or nothing if the document isn't at the version it replaces.
	// spec: SYN#conflicts
	pub async fn write_document(
		&self,
		account: Uuid,
		id: Uuid,
		replaces: Option<String>,
		contents: Bytes,
	) -> Result<Option<String>, Error> {
		let mode = replaces.map_or(PutMode::Create, |version| {
			PutMode::Update(UpdateVersion {
				e_tag: Some(version),
				version: None,
			})
		});
		let path = document_path(account, id);
		match self.0.put_opts(&path, contents.into(), mode.into()).await {
			Ok(kept) => {
				let version = kept.e_tag.ok_or_else(unversioned)?;
				Ok(Some(quoted(&version)))
			}
			Err(
				Error::Precondition { .. } | Error::AlreadyExists { .. } | Error::NotFound { .. },
			) => Ok(None),
			Err(error) => Err(error),
		}
	}

	/// The version of what is known of every recording in an account, or nothing for one that was
	/// deleted.
	pub async fn recordings(&self, account: Uuid) -> Result<HashMap<Uuid, Option<String>>, Error> {
		let folder = Path::from_iter(["recordings", &account.to_string()]);
		let mut found = self.0.list(Some(&folder));
		let mut recordings = HashMap::new();
		while let Some(object) = found.try_next().await? {
			let parts: Vec<_> = object.location.parts().skip(2).collect();
			let [id, piece] = &parts[..] else { continue };
			let Ok(id) = id.as_ref().parse() else {
				continue;
			};
			match piece.as_ref() {
				"removed" => {
					recordings.insert(id, None);
				}
				"about" => {
					let version = quoted(&object.e_tag.ok_or_else(unversioned)?);
					recordings.entry(id).or_insert(Some(version));
				}
				_ => {}
			}
		}
		Ok(recordings)
	}

	pub async fn recording(
		&self,
		account: Uuid,
		id: Uuid,
		piece: Piece,
	) -> Result<Option<GetResult>, Error> {
		match self.0.get(&recording_path(account, id, piece)).await {
			Ok(found) => Ok(Some(found)),
			Err(Error::NotFound { .. }) => Ok(None),
			Err(error) => Err(error),
		}
	}

	pub async fn describe_recording(
		&self,
		account: Uuid,
		id: Uuid,
		about: Bytes,
	) -> Result<String, Error> {
		let path = recording_path(account, id, Piece::About);
		let kept = self.0.put(&path, about.into()).await?;
		Ok(quoted(&kept.e_tag.ok_or_else(unversioned)?))
	}

	pub async fn write_sound(&self, account: Uuid, id: Uuid) -> Result<WriteMultipart, Error> {
		let path = recording_path(account, id, Piece::Sound);
		Ok(WriteMultipart::new(self.0.put_multipart(&path).await?))
	}

	pub async fn recording_removed(&self, account: Uuid, id: Uuid) -> Result<bool, Error> {
		let path = recording_path(account, id, Piece::Removed);
		match self.0.head(&path).await {
			Ok(_) => Ok(true),
			Err(Error::NotFound { .. }) => Ok(false),
			Err(error) => Err(error),
		}
	}

	/// Leaves only word that it was removed, and does so first in case the rest fails.
	pub async fn remove_recording(&self, account: Uuid, id: Uuid) -> Result<(), Error> {
		let removed = recording_path(account, id, Piece::Removed);
		self.0.put(&removed, Bytes::new().into()).await?;
		for piece in [Piece::Sound, Piece::About] {
			match self.0.delete(&recording_path(account, id, piece)).await {
				Ok(()) | Err(Error::NotFound { .. }) => {}
				Err(error) => return Err(error),
			}
		}
		Ok(())
	}

	/// The size of each file there is of a version of a model.
	pub async fn model(&self, name: &str, version: &str) -> Result<HashMap<String, u64>, Error> {
		let folder = Path::from_iter(["models", name, version]);
		let mut found = self.0.list(Some(&folder));
		let mut files = HashMap::new();
		while let Some(object) = found.try_next().await? {
			let parts: Vec<_> = object.location.parts().skip(3).collect();
			let parts: Vec<_> = parts.iter().map(AsRef::as_ref).collect();
			files.insert(parts.join("/"), object.size);
		}
		Ok(files)
	}

	/// What is in a file of a model, from some way into it.
	pub async fn model_file(
		&self,
		name: &str,
		version: &str,
		file: &str,
		from: u64,
	) -> Result<GetResult, Error> {
		let options = GetOptions {
			range: (from > 0).then_some(GetRange::Offset(from)),
			..GetOptions::default()
		};
		let path = model_path(name, version, file);
		self.0.get_opts(&path, options).await
	}

	pub async fn write_model_file(
		&self,
		name: &str,
		version: &str,
		file: &str,
	) -> Result<WriteMultipart, Error> {
		let path = model_path(name, version, file);
		Ok(WriteMultipart::new(self.0.put_multipart(&path).await?))
	}

	/// Every document there is.
	pub async fn all_documents(&self) -> Result<BTreeMap<Place, Listed>, Error> {
		let folder = Path::from("documents");
		let mut found = self.0.list(Some(&folder));
		let mut documents = BTreeMap::new();
		while let Some(object) = found.try_next().await? {
			let version = object.e_tag.as_deref().map(quoted);
			if let (Some((place, None)), Some(version)) = (placed(&object.location), version) {
				let changed = object.last_modified;
				documents.insert(place, Listed { version, changed });
			}
		}
		Ok(documents)
	}

	/// Every backup there is.
	pub async fn all_backups(&self) -> Result<BTreeMap<Place, Backups>, Error> {
		let folder = Path::from("backups");
		let mut found = self.0.list(Some(&folder));
		let mut backups = BTreeMap::<Place, Backups>::new();
		while let Some(object) = found.try_next().await? {
			if let Some((place, Some(day))) = placed(&object.location) {
				let made = object.last_modified;
				backups.entry(place).or_default().insert(day, made);
			}
		}
		Ok(backups)
	}

	// spec: UPK#backups
	pub async fn back_up(&self, place: Place, day: NaiveDate) -> Result<(), Error> {
		let from = document_path(place.account, place.document);
		self.0.copy(&from, &backup_path(place, day)).await
	}

	pub async fn backup(&self, place: Place, day: NaiveDate) -> Result<Bytes, Error> {
		self.0.get(&backup_path(place, day)).await?.bytes().await
	}

	pub async fn delete_backup(&self, place: Place, day: NaiveDate) -> Result<(), Error> {
		match self.0.delete(&backup_path(place, day)).await {
			Err(Error::NotFound { .. }) => Ok(()),
			done => done,
		}
	}

	/// What the last upkeep found. If it's damaged, it can be found out again.
	pub async fn upkeep<T: DeserializeOwned>(&self) -> Result<Option<T>, Error> {
		let found = match self.0.get(&Path::from(UPKEEP)).await {
			Ok(found) => found.bytes().await?,
			Err(Error::NotFound { .. }) => return Ok(None),
			Err(error) => return Err(error),
		};
		Ok(serde_json::from_slice(&found)
			.inspect_err(|error| warn!("starting over with upkeep: {error}"))
			.ok())
	}

	pub async fn keep_upkeep<T: Serialize>(&self, record: &T) -> Result<(), Error> {
		self.write(&Path::from(UPKEEP), record, PutMode::Overwrite)
			.await?;
		Ok(())
	}

	async fn read<T: DeserializeOwned>(&self, path: &Path) -> Result<Option<Read<T>>, Error> {
		let found = match self.0.get(path).await {
			Ok(found) => found,
			Err(Error::NotFound { .. }) => return Ok(None),
			Err(error) => return Err(error),
		};
		let version = UpdateVersion {
			e_tag: found.meta.e_tag.clone(),
			version: found.meta.version.clone(),
		};
		let record = serde_json::from_slice(&found.bytes().await?).map_err(unusable)?;
		Ok(Some(Read { record, version }))
	}

	async fn write<T: Serialize>(
		&self,
		path: &Path,
		record: &T,
		mode: PutMode,
	) -> Result<UpdateVersion, Error> {
		let bytes = serde_json::to_vec(record).map_err(unusable)?;
		let options = PutOptions::from(mode);
		Ok(self.0.put_opts(path, bytes.into(), options).await?.into())
	}

	// spec: ACC#what-is-kept
	async fn replace<T: Serialize>(
		&self,
		path: &Path,
		Read { record, version }: Read<T>,
	) -> Result<Option<Read<T>>, Error> {
		match self.write(path, &record, PutMode::Update(version)).await {
			Ok(version) => Ok(Some(Read { record, version })),
			Err(Error::Precondition { .. }) => Ok(None),
			Err(error) => Err(error),
		}
	}
}

fn unusable(source: serde_json::Error) -> Error {
	Error::Generic {
		store: "records",
		source: Box::new(source),
	}
}

/// Storage doesn't agree with itself on whether a version comes in quotes.
fn quoted(version: &str) -> String {
	format!("\"{}\"", version.trim_matches('"'))
}

fn unversioned() -> Error {
	Error::Generic {
		store: "records",
		source: "the storage doesn't give versions".into(),
	}
}

fn document_path(account: Uuid, id: Uuid) -> Path {
	Path::from_iter(["documents", &account.to_string(), &id.to_string()])
}

fn backup_path(Place { account, document }: Place, day: NaiveDate) -> Path {
	let (account, document) = (account.to_string(), document.to_string());
	Path::from_iter(["backups", &account, &document, &day.to_string()])
}

/// Which document something under `documents` or `backups` is for, and which day if it's a backup.
fn placed(path: &Path) -> Option<(Place, Option<NaiveDate>)> {
	let parts: Vec<_> = path.parts().skip(1).collect();
	let (place, day) = match &parts[..] {
		[account, document] => ((account, document), None),
		[account, document, day] => ((account, document), Some(day.as_ref().parse().ok()?)),
		_ => return None,
	};
	let place = Place {
		account: place.0.as_ref().parse().ok()?,
		document: place.1.as_ref().parse().ok()?,
	};
	Some((place, day))
}

fn recording_path(account: Uuid, id: Uuid, piece: Piece) -> Path {
	let (account, id) = (account.to_string(), id.to_string());
	let piece = match piece {
		Piece::Sound => "sound",
		Piece::About => "about",
		Piece::Removed => "removed",
	};
	Path::from_iter(["recordings", &account, &id, piece])
}

// spec: DIC#recognition-in-the-browser
fn model_path(name: &str, version: &str, file: &str) -> Path {
	Path::from_iter(["models", name, version].into_iter().chain(file.split('/')))
}

fn invite_path(hash: &str) -> Path {
	Path::from_iter(["invites", hash])
}

fn account_path(id: Uuid) -> Path {
	Path::from_iter(["accounts", &id.to_string()])
}
