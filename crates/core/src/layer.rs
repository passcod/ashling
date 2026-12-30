use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	format::{Formatting, Reformatting},
	saved::runs,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct LayerId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Kind {
	Transformation,
	Classification,
}

/// A floating classification area's bounds: the first and last atoms it covers, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
	pub start: AtomId,
	pub end: AtomId,
}

/// What a layer holds. A layer's areas are derived from this: in a transformation or fixed
/// classification layer they are the maximal runs of edited atoms, which is what keeps areas of
/// one layer from ever touching.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Content {
	Transformation {
		/// Atoms of the text beneath that this layer removes: the areas' inputs.
		#[serde(with = "runs")]
		removed: BTreeSet<AtomId>,
		/// Atoms this layer created and still holds: the areas' outputs.
		#[serde(with = "runs")]
		created: BTreeSet<AtomId>,
	},
	Fixed {
		#[serde(with = "runs")]
		marked: BTreeSet<AtomId>,
	},
	Floating {
		areas: Vec<Bounds>,
	},
}

impl Content {
	pub fn new(kind: Kind, floating: bool) -> Self {
		match (kind, floating) {
			(Kind::Transformation, _) => Self::Transformation {
				removed: BTreeSet::new(),
				created: BTreeSet::new(),
			},
			(Kind::Classification, false) => Self::Fixed {
				marked: BTreeSet::new(),
			},
			(Kind::Classification, true) => Self::Floating { areas: Vec::new() },
		}
	}

	pub fn kind(&self) -> Kind {
		match self {
			Self::Transformation { .. } => Kind::Transformation,
			Self::Fixed { .. } | Self::Floating { .. } => Kind::Classification,
		}
	}

	pub fn is_floating(&self) -> bool {
		matches!(self, Self::Floating { .. })
	}

	pub fn creates(&self, atom: AtomId) -> bool {
		matches!(self, Self::Transformation { created, .. } if created.contains(&atom))
	}

	pub fn removes(&self, atom: AtomId) -> bool {
		matches!(self, Self::Transformation { removed, .. } if removed.contains(&atom))
	}

	pub fn marks(&self, atom: AtomId) -> bool {
		matches!(self, Self::Fixed { marked } if marked.contains(&atom))
	}
}

/// A change to a floating layer's areas made as a side effect of an edit beneath it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloatingChange {
	pub layer: LayerId,
	pub before: Vec<Bounds>,
	pub after: Vec<Bounds>,
}

/// What a revert reverted, kept with the edit that made it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct RevertRecord {
	pub layer: LayerId,
	pub area: usize,
	pub input: String,
	pub output: String,
}

/// One edit in a layer's history, as the atom-level changes it made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
	pub at: u64,
	/// Atoms of the text beneath newly removed (transformation) or marked (fixed classification).
	#[serde(with = "runs", default, skip_serializing_if = "Vec::is_empty")]
	pub removed: Vec<AtomId>,
	/// Atoms this layer had created and the edit deleted (transformation), or had marked and the
	/// edit unmarked (fixed classification).
	#[serde(with = "runs", default, skip_serializing_if = "Vec::is_empty")]
	pub killed: Vec<AtomId>,
	#[serde(with = "runs", default, skip_serializing_if = "Vec::is_empty")]
	pub created: Vec<AtomId>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub floating: Vec<FloatingChange>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub formatted: Vec<Reformatting>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub revert: Option<RevertRecord>,
}

impl Edit {
	/// An edit that does nothing yet.
	pub fn new(at: u64) -> Self {
		Self {
			at,
			removed: Vec::new(),
			killed: Vec::new(),
			created: Vec::new(),
			floating: Vec::new(),
			formatted: Vec::new(),
			revert: None,
		}
	}

	pub fn touches(&self, atom: AtomId) -> bool {
		self.removed.contains(&atom) || self.created.contains(&atom)
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
	pub id: LayerId,
	pub name: Option<String>,
	pub started_at: u64,
	pub origin: Option<LayerId>,
	pub content: Content,
	/// What it formats. May hold atoms that are no longer in the text.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub formats: Vec<Formatting>,
	pub history: Vec<Edit>,
	/// How many edits of the history are in effect; the rest can be redone.
	pub done: usize,
	pub last_edit_at: Option<u64>,
	/// Whether the editor made it whole, so that the author's changes go in another.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub finished: bool,
}

impl Layer {
	pub fn new(id: LayerId, kind: Kind, floating: bool, name: Option<String>, at: u64) -> Self {
		Self {
			id,
			name,
			started_at: at,
			origin: None,
			content: Content::new(kind, floating),
			formats: Vec::new(),
			history: Vec::new(),
			done: 0,
			last_edit_at: None,
			finished: false,
		}
	}

	pub fn copy(&self, id: LayerId) -> Self {
		Self {
			id,
			origin: Some(self.id),
			..self.clone()
		}
	}

	// spec: EDT#new-layers
	pub fn label(&self) -> String {
		match &self.name {
			Some(name) => name.clone(),
			None => utc_label(self.started_at),
		}
	}

	pub fn push_edit(&mut self, edit: Edit) {
		self.last_edit_at = Some(edit.at);
		self.history.truncate(self.done);
		self.history.push(edit);
		self.done = self.history.len();
	}
}

/// Formats milliseconds since the Unix epoch as `YYYY-MM-DD HH:MM UTC`.
fn utc_label(ms: u64) -> String {
	let secs = ms / 1000;
	let days = (secs / 86_400) as i64;
	let (hour, minute) = ((secs % 86_400) / 3600, (secs % 3600) / 60);
	// Civil date from days since the epoch (Howard Hinnant's algorithm).
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097);
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = yoe + era * 400 + i64::from(month <= 2);
	format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn utc_labels() {
		assert_eq!(utc_label(0), "1970-01-01 00:00 UTC");
		assert_eq!(
			utc_label(1_798_761_600_000 + 3_723_000),
			"2027-01-01 01:02 UTC"
		);
		assert_eq!(utc_label(951_782_400_000), "2000-02-29 00:00 UTC");
	}
}
