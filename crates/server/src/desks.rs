//! Who is writing in each document, and what they've written that isn't uploaded yet. None of it is
//! stored: without it, changes made in two places are found when they're uploaded.

use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
	Json, Router,
	extract::{Path, State},
	response::sse::Event,
	routing::post,
};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};
use webauthn_rs::prelude::Uuid;

use crate::{
	accounts::{Accounts, Refused, locked},
	documents::Shelf,
};

/// How long a tab that stops listening keeps its place, in case it only lost its connection.
const GRACE: Duration = Duration::from_secs(10);
/// How much writing is held for those who start following late, in bytes.
const MOST_HELD: usize = 4 * 1024 * 1024;

/// What an author's devices are told.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub(crate) enum News {
	Kept {
		id: Uuid,
		version: String,
	},
	Writer {
		id: Uuid,
		writer: Option<Uuid>,
	},
	Asked {
		id: Uuid,
		by: Uuid,
	},
	Written {
		id: Uuid,
		from: u64,
		changes: Vec<Arc<RawValue>>,
	},
	Tabs {
		tabs: usize,
	},
}

impl News {
	pub(crate) fn event(&self) -> Result<Event, axum::Error> {
		let event = Event::default();
		match self {
			// Editors from before there was other news take every unnamed event for this.
			Self::Kept { .. } => event,
			Self::Writer { .. } => event.event("writer"),
			Self::Asked { .. } => event.event("asked"),
			Self::Written { .. } => event.event("written"),
			Self::Tabs { .. } => event.event("tabs"),
		}
		.json_data(self)
	}
}

#[derive(Default)]
pub(crate) struct Desks {
	desks: HashMap<Uuid, Desk>,
	/// How many times each tab is listening.
	tabs: HashMap<Uuid, usize>,
}

struct Desk {
	writer: Uuid,
	live: Option<Live>,
}

/// What was written after a version in the account.
#[derive(Debug, Clone, Serialize)]
struct Live {
	version: String,
	/// How many changes the writer had made by that version.
	at: u64,
	changes: Vec<Arc<RawValue>>,
}

impl Live {
	fn end(&self) -> u64 {
		self.at + self.changes.len() as u64
	}
}

impl Desks {
	/// Takes note of a new version. If the writer uploaded it, `at` is how many of its changes
	/// are in it.
	pub(crate) fn kept(&mut self, id: Uuid, version: &str, from: Option<(Uuid, u64)>) {
		let Some(desk) = self.desks.get_mut(&id) else {
			return;
		};
		let at = from.filter(|&(tab, _)| tab == desk.writer);
		desk.live = at.map(|(_, at)| {
			let changes = match desk.live.take() {
				Some(mut live) if (live.at..=live.end()).contains(&at) => {
					live.changes.split_off((at - live.at) as usize)
				}
				_ => Vec::new(),
			};
			Live {
				version: version.to_owned(),
				at,
				changes,
			}
		});
	}

	fn release(&mut self, tab: Uuid) -> Vec<News> {
		let mut released = Vec::new();
		self.desks.retain(|&id, desk| {
			let keep = desk.writer != tab;
			if !keep {
				released.push(News::Writer { id, writer: None });
			}
			keep
		});
		released
	}
}

/// A tab being told the news.
pub(crate) struct Presence {
	shelf: Arc<Shelf>,
	tab: Uuid,
}

#[derive(Serialize)]
pub(crate) struct Ready {
	tabs: usize,
	writers: HashMap<Uuid, Uuid>,
}

impl Presence {
	pub(crate) fn new(shelf: Arc<Shelf>, tab: Option<Uuid>) -> Self {
		let tab = tab.unwrap_or_default();
		let tabs = {
			let mut desks = locked(&shelf.desks);
			*desks.tabs.entry(tab).or_default() += 1;
			desks.tabs.len()
		};
		shelf.tell(News::Tabs { tabs });
		Self { shelf, tab }
	}

	pub(crate) fn ready(&self) -> Ready {
		let desks = locked(&self.shelf.desks);
		Ready {
			tabs: desks.tabs.len(),
			writers: desks.desks.iter().map(|(&id, d)| (id, d.writer)).collect(),
		}
	}
}

impl Drop for Presence {
	// spec: SYN#writing
	fn drop(&mut self) {
		let (shelf, tab) = (self.shelf.clone(), self.tab);
		let tabs = {
			let mut desks = locked(&shelf.desks);
			if let Some(count) = desks.tabs.get_mut(&tab) {
				*count -= 1;
				if *count > 0 {
					return;
				}
			}
			desks.tabs.remove(&tab);
			desks.tabs.len()
		};
		shelf.tell(News::Tabs { tabs });
		if let Ok(runtime) = tokio::runtime::Handle::try_current() {
			runtime.spawn(async move {
				tokio::time::sleep(GRACE).await;
				let released = {
					let mut desks = locked(&shelf.desks);
					if desks.tabs.contains_key(&tab) {
						return;
					}
					desks.release(tab)
				};
				for news in released {
					shelf.tell(news);
				}
			});
		}
	}
}

pub(crate) fn routes() -> Router<Accounts> {
	Router::new()
		.route("/documents/{id}/writer", post(claim))
		.route("/documents/{id}/writer/release", post(release))
		.route("/documents/{id}/live", post(write).get(follow))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum How {
	/// Only if nobody else is writing.
	Free,
	/// Asks whoever is writing to hand over.
	Ask,
	/// Whatever anyone else is doing.
	Force,
}

#[derive(Deserialize)]
struct Claim {
	tab: Uuid,
	how: How,
	/// The version in the account that the tab's document follows on from, if it knows.
	base: Option<Base>,
}

#[derive(Deserialize)]
struct Base {
	version: String,
	at: u64,
	/// What changed in the tab since then.
	changes: Vec<Value>,
}

#[derive(Serialize)]
struct Desked {
	writer: Option<Uuid>,
	/// Up to where the server has what was written, as the writer counts its changes.
	end: Option<u64>,
}

impl Desked {
	fn of(desk: Option<&Desk>) -> Json<Self> {
		Json(Self {
			writer: desk.map(|desk| desk.writer),
			end: desk.and_then(|desk| desk.live.as_ref()).map(Live::end),
		})
	}
}

// spec: SYN#writing
async fn claim(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	Json(Claim { tab, how, base }): Json<Claim>,
) -> Result<Json<Desked>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let (answer, news) = {
		let mut desks = locked(&shelf.desks);
		let held = desks.desks.get(&id).map(|desk| desk.writer);
		let present = held.is_some_and(|writer| desks.tabs.contains_key(&writer));
		let taken = match held {
			None => true,
			// It has something to add to what's known.
			Some(writer) if writer == tab => base.is_some(),
			Some(_) => match how {
				How::Free => false,
				How::Ask => !present,
				How::Force => true,
			},
		};
		if taken {
			let live = base.map(|base| Live {
				version: base.version,
				at: base.at,
				changes: raw(&base.changes),
			});
			desks.desks.insert(id, Desk { writer: tab, live });
		}
		let news = if taken {
			Some(News::Writer {
				id,
				writer: Some(tab),
			})
		} else if matches!(how, How::Ask) && held != Some(tab) {
			Some(News::Asked { id, by: tab })
		} else {
			None
		};
		(Desked::of(desks.desks.get(&id)), news)
	};
	if let Some(news) = news {
		shelf.tell(news);
	}
	Ok(answer)
}

fn raw(changes: &[Value]) -> Vec<Arc<RawValue>> {
	changes
		.iter()
		.filter_map(|change| serde_json::value::to_raw_value(change).ok())
		.map(Arc::from)
		.collect()
}

#[derive(Deserialize)]
struct Release {
	tab: Uuid,
	/// Who to hand over to.
	to: Option<Uuid>,
}

async fn release(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	Json(Release { tab, to }): Json<Release>,
) -> Result<Json<Desked>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let (answer, released, to) = {
		let mut desks = locked(&shelf.desks);
		// Someone who has left since asking would keep everyone else from writing.
		let to = to.filter(|to| desks.tabs.contains_key(to));
		let released = desks.desks.get(&id).is_some_and(|desk| desk.writer == tab);
		if released {
			desks.desks.remove(&id);
			if let Some(writer) = to {
				desks.desks.insert(id, Desk { writer, live: None });
			}
		}
		(Desked::of(desks.desks.get(&id)), released, to)
	};
	if released {
		shelf.tell(News::Writer { id, writer: to });
	}
	Ok(answer)
}

#[derive(Deserialize)]
struct Written {
	tab: Uuid,
	/// How many changes the writer had made before these.
	from: u64,
	changes: Vec<Value>,
}

// spec: SYN#writing
async fn write(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
	Json(Written { tab, from, changes }): Json<Written>,
) -> Result<Json<Desked>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let changes = raw(&changes);
	let (answer, written) = {
		let mut desks = locked(&shelf.desks);
		let desk = desks.desks.get_mut(&id).filter(|desk| desk.writer == tab);
		let live = desk.and_then(|desk| desk.live.as_mut());
		let written = match live {
			Some(live) if (live.at..=live.end()).contains(&from) => {
				live.changes.truncate((from - live.at) as usize);
				live.changes.extend(changes.iter().cloned());
				true
			}
			_ => false,
		};
		if let Some(desk) = desks.desks.get_mut(&id)
			&& let Some(live) = &desk.live
			&& live.changes.iter().map(|c| c.get().len()).sum::<usize>() > MOST_HELD
		{
			desk.live = None;
		}
		(Desked::of(desks.desks.get(&id)), written)
	};
	if written {
		shelf.tell(News::Written { id, from, changes });
	}
	Ok(answer)
}

#[derive(Serialize)]
struct Followed {
	writer: Uuid,
	#[serde(flatten)]
	live: Live,
}

/// What has been written since the version in the account.
async fn follow(
	State(accounts): State<Accounts>,
	jar: CookieJar,
	Path(id): Path<Uuid>,
) -> Result<Json<Option<Followed>>, Refused> {
	let (session, _) = accounts.signed_in(&jar).await?;
	let shelf = accounts.0.shelves.of(session.account);
	let desks = locked(&shelf.desks);
	let desk = desks.desks.get(&id);
	Ok(Json(desk.and_then(|desk| {
		Some(Followed {
			writer: desk.writer,
			live: desk.live.clone()?,
		})
	})))
}
