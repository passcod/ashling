//! What is done with documents every day: backing them up, and removing what was deleted long ago.

use std::{
	collections::BTreeMap,
	error::Error,
	io::{BufReader, Read, Write as _},
	time::Duration,
};

use axum::{Router, body::Bytes, extract::State, http::StatusCode, routing::get};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tracing::{info, warn};
use webauthn_rs::prelude::Uuid;

use crate::{
	accounts::{Accounts, locked},
	records::{Backups, Listed, Place},
};

/// How long a deleted document can be restored for.
const DELETED: TimeDelta = TimeDelta::days(30);
/// How long backups are kept once there is no more use for them. It's done once a day, so this is
/// short enough to be sure of keeping to 30 days.
const BACKUPS: TimeDelta = TimeDelta::days(28);
/// How often to see whether there is upkeep to do.
const CHECK: Duration = Duration::from_secs(60 * 60);

/// What the last upkeep found, so that the next needs to read only what changed since.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Found {
	/// The day it was last finished.
	day: Option<NaiveDate>,
	documents: BTreeMap<String, Known>,
	/// When documents that have backups were first found to be missing.
	missing: BTreeMap<String, DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
	version: String,
	condition: Condition,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Condition {
	Kept,
	/// When it was deleted, in milliseconds since 1970.
	Deleted(i64),
	Removed,
}

/// What was done.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
	pub backed_up: usize,
	pub removed: usize,
	pub backups_deleted: usize,
	/// How many documents there was trouble with.
	pub failed: usize,
}

#[derive(Default, Deserialize)]
struct Header {
	deleted: Option<i64>,
	#[serde(default)]
	removed: bool,
}

pub(crate) fn routes() -> Router<Accounts> {
	Router::new().route("/upkeep", get(report))
}

// spec: UPK#schedule
async fn report(State(accounts): State<Accounts>) -> StatusCode {
	let day = *locked(&accounts.0.upkept);
	if day.is_some_and(|day| Utc::now().date_naive() - day <= TimeDelta::days(1)) {
		StatusCode::NO_CONTENT
	} else {
		StatusCode::SERVICE_UNAVAILABLE
	}
}

fn key(place: Place) -> String {
	format!("{}/{}", place.account, place.document)
}

/// Reads only what's needed, as a document can be large and the server is small.
fn condition_of(contents: &[u8]) -> Result<Condition, serde_json::Error> {
	let header: Header = serde_json::from_reader(BufReader::new(GzDecoder::new(contents)))?;
	Ok(match header {
		Header { removed: true, .. } => Condition::Removed,
		Header {
			deleted: Some(at), ..
		} => Condition::Deleted(at),
		Header { .. } => Condition::Kept,
	})
}

fn compressed(contents: &[u8]) -> Result<Bytes, std::io::Error> {
	let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
	encoder.write_all(contents)?;
	Ok(encoder.finish()?.into())
}

// spec: UPK#restoring
/// Makes a backup into a separate document that isn't deleted.
fn separate(contents: &[u8]) -> Result<Bytes, Box<dyn Error>> {
	let mut text = String::new();
	GzDecoder::new(contents).read_to_string(&mut text)?;
	let mut fields: BTreeMap<&str, &RawValue> = serde_json::from_str(&text)?;
	fields.remove("deleted");
	let other = RawValue::from_string("true".into())?;
	fields.insert("other", &other);
	Ok(compressed(&serde_json::to_vec(&fields)?)?)
}

impl Accounts {
	/// Does the upkeep of each day for as long as the server runs.
	// spec: UPK#schedule
	pub async fn keep_up(self) {
		let mut done = None;
		loop {
			let now = Utc::now();
			if done != Some(now.date_naive()) {
				match self.upkeep(now).await {
					Ok(Some(done)) => info!("upkeep: {done:?}"),
					Ok(None) => done = Some(now.date_naive()),
					Err(error) => warn!("upkeep failed: {error}"),
				}
			}
			tokio::time::sleep(CHECK).await;
		}
	}

	/// Does the upkeep of the day, unless it's been done.
	pub async fn upkeep(&self, now: DateTime<Utc>) -> Result<Option<Done>, object_store::Error> {
		let records = &self.0.records;
		let today = now.date_naive();
		let mut found: Found = records.upkeep().await?.unwrap_or_default();
		if found.day == Some(today) {
			*locked(&self.0.upkept) = Some(today);
			return Ok(None);
		}

		let documents = records.all_documents().await?;
		let mut backups = records.all_backups().await?;
		let mut done = Done::default();
		let mut known = BTreeMap::new();
		for (&place, listed) in &documents {
			let before = found.documents.remove(&key(place));
			let backups = backups.remove(&place).unwrap_or_default();
			match self
				.keep_document(place, listed, before, backups, now, &mut done)
				.await
			{
				Ok(now_known) => {
					known.insert(key(place), now_known);
				}
				Err(error) => {
					warn!("upkeep of document {}: {error}", place.document);
					done.failed += 1;
				}
			}
		}

		// Those that are left have no document.
		let mut missing = BTreeMap::new();
		for (place, backups) in backups {
			let since = found.missing.remove(&key(place)).unwrap_or(now);
			missing.insert(key(place), since);
			if now - since >= BACKUPS {
				for &day in backups.keys() {
					match records.delete_backup(place, day).await {
						Ok(()) => done.backups_deleted += 1,
						Err(error) => {
							warn!("deleting a backup of {}: {error}", place.document);
							done.failed += 1;
						}
					}
				}
			}
		}

		let day = if done.failed == 0 {
			Some(today)
		} else {
			found.day
		};
		records
			.keep_upkeep(&Found {
				day,
				documents: known,
				missing,
			})
			.await?;
		if day == Some(today) {
			*locked(&self.0.upkept) = Some(today);
		}
		Ok(Some(done))
	}

	async fn keep_document(
		&self,
		place: Place,
		listed: &Listed,
		before: Option<Known>,
		mut backups: Backups,
		now: DateTime<Utc>,
		done: &mut Done,
	) -> Result<Known, object_store::Error> {
		let records = &self.0.records;
		let condition = match before {
			Some(known) if known.version == listed.version => known.condition,
			_ => {
				let found = records.document(place.account, place.document).await?;
				let contents = found.map(|(_, contents)| contents).unwrap_or_default();
				condition_of(&contents).unwrap_or_else(|error| {
					// spec: UPK#removal
					warn!("document {} can't be read: {error}", place.document);
					Condition::Kept
				})
			}
		};
		let mut known = Known {
			version: listed.version.clone(),
			condition,
		};

		// spec: UPK#backups
		if matches!(condition, Condition::Removed) {
			if now - listed.changed >= BACKUPS {
				for &day in backups.keys() {
					records.delete_backup(place, day).await?;
					done.backups_deleted += 1;
				}
			}
			return Ok(known);
		}
		let today = now.date_naive();
		let stale = backups
			.values()
			.max()
			.is_none_or(|&at| at <= listed.changed);
		if stale && !backups.contains_key(&today) {
			records.back_up(place, today).await?;
			backups.insert(today, now);
			done.backed_up += 1;
		}
		let days: Vec<_> = backups.into_keys().collect();
		for pair in days.windows(2) {
			if today - pair[1] >= BACKUPS {
				records.delete_backup(place, pair[0]).await?;
				done.backups_deleted += 1;
			}
		}

		// spec: UPK#removal
		if let Condition::Deleted(at) = condition {
			// A device whose clock is ahead would otherwise put it off.
			let at = at.min(listed.changed.timestamp_millis());
			if now.timestamp_millis() - at > DELETED.num_milliseconds() {
				let removed =
					compressed(br#"{"format":"ashling","removed":true}"#).map_err(|source| {
						object_store::Error::Generic {
							store: "upkeep",
							source: Box::new(source),
						}
					})?;
				let replaces = Some(listed.version.clone());
				let (account, id) = (place.account, place.document);
				// If it changed meanwhile, it's for tomorrow to look at again.
				if let Some(version) = records
					.write_document(account, id, replaces, removed)
					.await?
				{
					let shelf = self.0.shelves.of(account);
					shelf.kept(id, version.clone(), None).await;
					known = Known {
						version,
						condition: Condition::Removed,
					};
					done.removed += 1;
				}
			}
		}
		Ok(known)
	}

	/// The days there is a backup of a document for.
	pub async fn backups(&self, document: Uuid) -> Result<Vec<NaiveDate>, Box<dyn Error>> {
		Ok(self.find(document).await?.1.into_keys().collect())
	}

	/// Restores a document as it was on a day. Returns the day of the backup, and the identifier of
	/// the document it's now in.
	// spec: UPK#restoring
	pub async fn restore(
		&self,
		document: Uuid,
		day: NaiveDate,
	) -> Result<(NaiveDate, Uuid), Box<dyn Error>> {
		let (place, backups) = self.find(document).await?;
		let day = *backups
			.range(..=day)
			.next_back()
			.ok_or("there is no backup from that day or before")?
			.0;
		let contents = separate(&self.0.records.backup(place, day).await?)?;
		let id = Uuid::new_v4();
		let added = self
			.0
			.records
			.write_document(place.account, id, None, contents)
			.await?;
		added.ok_or("it couldn't be added")?;
		Ok((day, id))
	}

	async fn find(&self, document: Uuid) -> Result<(Place, Backups), Box<dyn Error>> {
		let backups = self.0.records.all_backups().await?;
		let mut found = backups.into_iter().filter(|(p, _)| p.document == document);
		let one = found
			.next()
			.ok_or("there are no backups of that document")?;
		if found.next().is_some() {
			return Err("more than one account has a document with that identifier".into());
		}
		Ok(one)
	}
}
