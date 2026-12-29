//! What is kept about invites and accounts.

use std::{
	sync::Arc,
	time::{SystemTime, UNIX_EPOCH},
};

use data_encoding::HEXLOWER;
use object_store::{
	Error, ObjectStore, ObjectStoreExt as _, PutMode, PutOptions, UpdateVersion, path::Path,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest as _, Sha256};
use webauthn_rs::prelude::{Passkey, Uuid};

const VERSION: u32 = 1;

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
	pub sessions: Vec<KeptSession>,
}

impl Account {
	pub fn new(key: Passkey) -> Self {
		Self {
			version: VERSION,
			created: now(),
			passkeys: vec![KeptPasskey::new(key)],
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

pub fn now() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |since| since.as_millis() as u64)
}

pub fn hash(secret: &str) -> String {
	HEXLOWER.encode(&Sha256::digest(secret))
}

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

fn invite_path(hash: &str) -> Path {
	Path::from_iter(["invites", hash])
}

fn account_path(id: Uuid) -> Path {
	Path::from_iter(["accounts", &id.to_string()])
}
