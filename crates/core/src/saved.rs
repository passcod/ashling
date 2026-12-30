use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	document::Document,
	layer::{Bounds, Content},
};

/// The version of the saved form this code writes.
const VERSION: u32 = 3;
/// Those it writes where nothing would be lost, for editors that don't know the latest: without
/// named styles, and without any formatting.
const UNNAMED: u32 = 2;
const PLAIN: u32 = 1;

#[derive(Serialize)]
struct Saving<'a> {
	version: u32,
	document: &'a Document,
}

#[derive(Deserialize)]
struct Header {
	version: u32,
}

#[derive(Deserialize)]
struct Saved {
	document: Document,
}

/// The most characters a list or set can hold, so that a damaged file can't exhaust memory.
const MOST: u64 = 1 << 24;

/// Why a saved document can't be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
	/// It was saved in a form this code doesn't know.
	Version(u32),
	Damaged(String),
}

impl fmt::Display for Unreadable {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Version(v) => write!(f, "saved by a different version of the editor ({v})"),
			Self::Damaged(why) => write!(f, "the saved document is damaged: {why}"),
		}
	}
}

impl std::error::Error for Unreadable {}

impl Document {
	/// The document's whole state, including every layer's edit history, as JSON.
	///
	/// Reads it back first, so what this returns is known to restore the same document.
	// spec: DOC#keeping-the-document
	pub fn save(&self) -> Result<String, Unreadable> {
		let damaged = |why: String| Unreadable::Damaged(why);
		let json = serde_json::to_string(&Saving {
			// spec: SAV#file
			version: if !self.styles.is_empty() {
				VERSION
			} else if self.is_styled() {
				UNNAMED
			} else {
				PLAIN
			},
			document: self,
		})
		.map_err(|e| damaged(e.to_string()))?;
		if Self::restore(&json)? == *self {
			Ok(json)
		} else {
			Err(damaged("it doesn't restore the same document".into()))
		}
	}

	// spec: SAV#file
	pub fn restore(json: &str) -> Result<Self, Unreadable> {
		let damaged = |e: serde_json::Error| Unreadable::Damaged(e.to_string());
		let Header { version } = serde_json::from_str(json).map_err(damaged)?;
		if !(PLAIN..=VERSION).contains(&version) {
			return Err(Unreadable::Version(version));
		}
		let Saved { document } = serde_json::from_str(json).map_err(damaged)?;
		match document.fault() {
			None => Ok(document),
			Some(why) => Err(Unreadable::Damaged(why.into())),
		}
	}

	/// What the rest of the code relies on and the saved form's shape alone doesn't guarantee.
	fn fault(&self) -> Option<&'static str> {
		let atom = |a: &AtomId| a.ix() < self.atoms.len();
		let layer = |l: u32| (l as usize) < self.layers.len();
		let bounds = |b: &Bounds| {
			atom(&b.start) && atom(&b.end) && self.atoms.index(b.start) <= self.atoms.index(b.end)
		};
		for (i, l) in self.layers.iter().enumerate() {
			if l.id.0 as usize != i || l.origin.is_some_and(|o| !layer(o.0)) {
				return Some("a layer has the wrong identity");
			}
			if l.done > l.history.len() {
				return Some("a layer's history is incomplete");
			}
			let content = match &l.content {
				Content::Transformation { removed, created } => {
					removed.iter().chain(created).all(atom)
				}
				Content::Fixed { marked } => marked.iter().all(atom),
				Content::Floating { areas } => areas.iter().all(bounds),
			};
			let history = l.history.iter().all(|e| {
				e.removed
					.iter()
					.chain(&e.killed)
					.chain(&e.created)
					.all(atom)
					&& e.floating
						.iter()
						.all(|c| layer(c.layer.0) && c.before.iter().chain(&c.after).all(bounds))
					&& e.formatted.iter().flat_map(|c| &c.atoms).all(atom)
			});
			let formats = l.formats.iter().flat_map(|f| &f.atoms).all(atom);
			if !content || !history || !formats {
				return Some("a layer refers to text that doesn't exist");
			}
		}
		if self.active.0 as usize >= self.branches.len() {
			return Some("the active branch doesn't exist");
		}
		for (i, b) in self.branches.iter().enumerate() {
			if b.id.0 as usize != i {
				return Some("a branch has the wrong identity");
			}
			if !b
				.stack
				.iter()
				.all(|l| layer(l.0) && b.states.contains_key(l))
			{
				return Some("a branch refers to a layer that doesn't exist");
			}
			if !b
				.stack
				.is_sorted_by_key(|&l| self.layer(l).content.is_floating())
			{
				return Some("a branch's layers are out of order");
			}
		}
		None
	}
}

/// Saves atoms as runs of consecutive identities, `[first, count]`, in order. Text is mostly typed
/// in sequence, so this keeps whole paragraphs to one pair of numbers.
pub(crate) mod runs {
	use serde::{Deserializer, Serializer, de::Error};

	use super::*;

	pub trait Atoms: FromIterator<AtomId> {
		fn atoms(&self) -> impl Iterator<Item = AtomId>;
	}

	impl Atoms for Vec<AtomId> {
		fn atoms(&self) -> impl Iterator<Item = AtomId> {
			self.iter().copied()
		}
	}

	impl Atoms for BTreeSet<AtomId> {
		fn atoms(&self) -> impl Iterator<Item = AtomId> {
			self.iter().copied()
		}
	}

	pub fn serialize<T: Atoms, S: Serializer>(value: &T, to: S) -> Result<S::Ok, S::Error> {
		let mut runs: Vec<(u32, u32)> = Vec::new();
		for AtomId(a) in value.atoms() {
			match runs.last_mut() {
				Some((first, count)) if *first + *count == a => *count += 1,
				_ => runs.push((a, 1)),
			}
		}
		runs.serialize(to)
	}

	pub fn deserialize<'de, T: Atoms, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
		let runs = Vec::<(u32, u32)>::deserialize(from)?;
		let total: u64 = runs.iter().map(|&(_, n)| u64::from(n)).sum();
		if total > MOST
			|| runs
				.iter()
				.any(|(first, n)| first.checked_add(*n).is_none())
		{
			return Err(D::Error::custom("a run of characters is too long"));
		}
		Ok(runs
			.into_iter()
			.flat_map(|(first, n)| (first..first + n).map(AtomId))
			.collect())
	}
}
