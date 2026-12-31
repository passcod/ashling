use serde::{Deserialize, Serialize};

use crate::{
	document::{Document, Refusal},
	edit::Side,
	format::{Definition, Styled},
	layer::{Kind, LayerId},
	prose::PARAGRAPH,
	view::Setting,
};

/// The idle time after which typing starts a new layer, in milliseconds.
pub const IDLE: u64 = 60 * 60 * 1000;

/// One entry of a document's operation log. Replaying a document's log from an empty document
/// rebuilds it exactly. Times are milliseconds since the Unix epoch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
	NewLayer {
		kind: Kind,
		floating: bool,
		name: Option<String>,
		at: u64,
		/// See [`Layer::finished`](crate::layer::Layer::finished).
		#[serde(default, skip_serializing_if = "std::ops::Not::not")]
		finished: bool,
	},
	Change {
		from: usize,
		to: usize,
		text: String,
		at: u64,
		side: Option<Side>,
	},
	/// A change to text that is classified in part, which only takes on the classifications that
	/// cover all of it.
	Overwrite {
		from: usize,
		to: usize,
		text: String,
		at: u64,
		side: Option<Side>,
	},
	/// A change that puts in text classified where it was copied from, and so doesn't take on the
	/// classifications of what it replaces.
	Paste {
		from: usize,
		to: usize,
		text: String,
		at: u64,
		side: Option<Side>,
		/// Whether it has formatting of its own, and so isn't formatted like what is around it.
		#[serde(default, skip_serializing_if = "std::ops::Not::not")]
		dressed: bool,
	},
	/// A change to a finished layer, which may have others above it.
	Extend {
		layer: LayerId,
		from: usize,
		to: usize,
		text: String,
		at: u64,
	},
	Declare {
		from: usize,
		to: usize,
		layer: Option<LayerId>,
		output: Option<String>,
		at: u64,
	},
	/// Takes a range out of a classification layer, or the area at an offset.
	Unclassify {
		from: usize,
		to: usize,
		layer: LayerId,
		at: u64,
	},
	/// Gives characters, or the paragraphs a range touches, a value for a property.
	Format {
		from: usize,
		to: usize,
		paragraph: bool,
		property: String,
		value: String,
		at: u64,
		/// Whether it goes with the edit before it.
		#[serde(default, skip_serializing_if = "std::ops::Not::not")]
		amend: bool,
	},
	Style {
		setting: String,
		value: Option<String>,
	},
	/// Defines a named style: the next, or again one there is.
	Name {
		style: usize,
		name: String,
		look: Vec<Setting>,
		removed: bool,
	},
	SetState {
		layer: LayerId,
		applied: bool,
		shown: bool,
	},
	Rename {
		layer: LayerId,
		name: Option<String>,
	},
	Revert {
		layer: LayerId,
		area: usize,
		at: u64,
	},
	Fork,
	LeavePreview,
	Undo,
	Redo,
}

/// A change, made another way.
struct Moved {
	from: usize,
	to: usize,
	text: String,
	styled: Vec<Styled>,
}

impl Document {
	/// Applies one logged operation exactly as recorded.
	pub fn apply(&mut self, op: &Op) -> Result<(), Refusal> {
		match op {
			Op::NewLayer {
				kind,
				floating,
				name,
				at,
				finished,
			} => {
				let layer = self.new_layer(*kind, *floating, name.clone(), *at)?;
				self.layer_mut(layer).finished = *finished;
				Ok(())
			}
			Op::Change {
				from,
				to,
				text,
				at,
				side,
			} => self.replace(*from, *to, text, *at, *side),
			Op::Overwrite {
				from,
				to,
				text,
				at,
				side,
			} => self.overwrite(*from, *to, text, *at, *side),
			Op::Unclassify {
				from,
				to,
				layer,
				at,
			} => self.unclassify(*from, *to, *layer, *at),
			Op::Paste {
				from,
				to,
				text,
				at,
				side,
				dressed,
			} => self.put(*from, *to, text, *at, *side, *dressed),
			Op::Format {
				from,
				to,
				paragraph,
				property,
				value,
				at,
				amend,
			} => self.reformat(*from, *to, *paragraph, property, value, *at, *amend),
			Op::Name {
				style,
				name,
				look,
				removed,
			} => self.define(
				*style,
				Definition {
					name: name.clone(),
					look: look
						.iter()
						.map(|s| (s.setting.clone(), s.value.clone()))
						.collect(),
					removed: *removed,
				},
			),
			Op::Style { setting, value } => {
				match value {
					Some(value) => self.style.insert(setting.clone(), value.clone()),
					None => self.style.remove(setting),
				};
				Ok(())
			}
			Op::Extend {
				layer,
				from,
				to,
				text,
				at,
			} => self.extend(*layer, *from, *to, text, *at),
			Op::Declare {
				from,
				to,
				layer,
				output,
				at,
			} => self.declare(*from, *to, *layer, output.as_deref(), *at),
			Op::SetState {
				layer,
				applied,
				shown,
			} => self.set_state(*layer, *applied, *shown),
			Op::Rename { layer, name } => self.rename(*layer, name.clone()),
			Op::Revert { layer, area, at } => self.revert(*layer, *area, *at),
			Op::Fork => self.fork().map(drop),
			Op::LeavePreview => self.leave_preview(),
			Op::Undo => self.undo(),
			Op::Redo => self.redo(),
		}
	}

	// spec: DOC#keeping-the-document
	pub fn replay<'a>(ops: impl IntoIterator<Item = &'a Op>) -> Result<Self, Refusal> {
		let mut doc = Self::new();
		for op in ops {
			doc.apply(op)?;
		}
		Ok(doc)
	}

	/// Applies operations as one: if any is refused, the document is left as it was.
	pub(crate) fn run(&mut self, ops: Vec<Op>) -> Result<Vec<Op>, Refusal> {
		if let [op] = ops.as_slice() {
			self.apply(op)?;
			return Ok(ops);
		}
		let before = self.clone();
		for op in &ops {
			if let Err(refusal) = self.apply(op) {
				*self = before;
				return Err(refusal);
			}
		}
		Ok(ops)
	}

	fn needs_new_layer(&self, now: u64, typed: bool) -> bool {
		match self.active_layer().map(|l| self.layer(l)) {
			None => true,
			Some(layer) if layer.content.kind() == Kind::Classification => true,
			// spec: EDT#new-layers
			Some(layer) if layer.finished => true,
			Some(layer) => typed && layer.last_edit_at.is_some_and(|t| now >= t + IDLE),
		}
	}

	pub(crate) fn transformation_layer_first(&self, now: u64, typed: bool, op: Op) -> Vec<Op> {
		let mut ops = Vec::with_capacity(2);
		// spec: EDT#typing
		if self.is_editable() && self.needs_new_layer(now, typed) {
			ops.push(Op::NewLayer {
				kind: Kind::Transformation,
				floating: false,
				name: None,
				at: now,
				finished: false,
			});
		}
		ops.push(op);
		ops
	}

	/// Records a change the author typed: the projected range `from..to` replaced by `text`.
	/// Starts a new transformation layer first where typing needs one. Returns the operations to
	/// log.
	pub fn type_change(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		now: u64,
		side: Option<Side>,
	) -> Result<Vec<Op>, Refusal> {
		self.type_styled(from, to, text, Vec::new(), now, side)
	}

	/// The same, with formatting chosen for it.
	pub fn type_styled(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		styled: Vec<Styled>,
		now: u64,
		side: Option<Side>,
	) -> Result<Vec<Op>, Refusal> {
		self.put_text(from, to, text, styled, false, now, side)
	}

	/// The same with plain text pasted from elsewhere.
	pub fn paste_plain(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		styled: Vec<Styled>,
		now: u64,
		side: Option<Side>,
	) -> Result<Vec<Op>, Refusal> {
		self.put_text(from, to, text, styled, true, now, side)
	}

	#[expect(
		clippy::too_many_arguments,
		reason = "each says something else of the change"
	)]
	fn put_text(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		styled: Vec<Styled>,
		pasted: bool,
		now: u64,
		side: Option<Side>,
	) -> Result<Vec<Op>, Refusal> {
		let Moved {
			from,
			to,
			text,
			styled: moved,
		} = self.keep_paragraphs(from, to, text);
		let at = now;
		let replaces = from < to && !text.is_empty();
		let change = if replaces && pasted {
			// spec: EDT#copying-and-pasting
			Op::Paste {
				from,
				to,
				text,
				at,
				side,
				dressed: false,
			}
		} else if replaces && self.is_classified_in_part(from, to) {
			// spec: EDT#typing
			Op::Overwrite {
				from,
				to,
				text,
				at,
				side,
			}
		} else {
			Op::Change {
				from,
				to,
				text,
				at,
				side,
			}
		};
		let change = self.transformation_layer_first(now, true, change);
		if styled.is_empty() && moved.is_empty() {
			return self.run(change);
		}
		self.together(|doc| {
			let mut ops = doc.run(change)?;
			ops.extend(doc.dress([styled, moved].concat(), now)?);
			Ok(ops)
		})
	}

	/// Leaves the document as it was if what is done is refused.
	pub(crate) fn together<T>(
		&mut self,
		act: impl FnOnce(&mut Self) -> Result<T, Refusal>,
	) -> Result<T, Refusal> {
		let before = self.clone();
		act(self).inspect_err(|_| *self = before)
	}

	/// The same change made so that paragraphs keep their formatting when others are added or taken
	/// away in front of them. A paragraph's formatting goes with the break that starts it, and which
	/// of two breaks in a row is added or removed makes no other difference.
	// spec: FMT#formatting-of-paragraphs
	fn keep_paragraphs(&self, from: usize, to: usize, text: &str) -> Moved {
		let as_is = |styled| Moved {
			from,
			to,
			text: text.to_owned(),
			styled,
		};
		let adds = from == to && text.ends_with(PARAGRAPH);
		let removes = from + 1 == to && text.is_empty();
		if !adds && !removes {
			return as_is(Vec::new());
		}
		let shown: Vec<char> = self.view().text.chars().collect();
		let starts = from == 0 || shown.get(from - 1) == Some(&PARAGRAPH);
		if !starts || to > shown.len() {
			return as_is(Vec::new());
		}
		if adds {
			let formats = self.paragraph_formats(from);
			if formats.is_empty() || shown.get(from).is_none_or(|&c| c == PARAGRAPH) {
				return as_is(Vec::new());
			}
			if from > 0 {
				let mut text = text.to_owned();
				text.pop();
				text.insert(0, PARAGRAPH);
				return Moved {
					from: from - 1,
					to: to - 1,
					text,
					styled: Vec::new(),
				};
			}
			let at = text.chars().count();
			let there = formats.iter().map(|s| Styled {
				from: at,
				to: at,
				..s.clone()
			});
			let here = formats.iter().map(|s| Styled {
				value: String::new(),
				..s.clone()
			});
			return as_is(there.chain(here).collect());
		}
		let plain = |at| self.paragraph_formats(at).is_empty();
		if shown[from] != PARAGRAPH || (plain(from) && plain(from + 1)) {
			return as_is(Vec::new());
		}
		if from > 0 {
			return Moved {
				from: from - 1,
				to: to - 1,
				text: String::new(),
				styled: Vec::new(),
			};
		}
		let next = self.paragraph_formats(1);
		let gone = self.paragraph_formats(0).into_iter().map(|s| Styled {
			value: String::new(),
			..s
		});
		let moved = next.into_iter().map(|s| Styled {
			from: 0,
			to: 0,
			..s
		});
		as_is(gone.chain(moved).collect())
	}

	pub fn declare_area(
		&mut self,
		from: usize,
		to: usize,
		layer: Option<LayerId>,
		output: Option<&str>,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Declare {
			from,
			to,
			layer,
			output: output.map(str::to_owned),
			at: now,
		}])
	}

	/// Takes a range of the text out of a classification layer, or the area at an offset.
	// spec: EDT#unclassifying
	pub fn unclassify_area(
		&mut self,
		from: usize,
		to: usize,
		layer: LayerId,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		let op = Op::Unclassify {
			from,
			to,
			layer,
			at: now,
		};
		let floating = self.stack().contains(&layer) && self.layer(layer).content.is_floating();
		if floating {
			self.run(self.transformation_layer_first(now, false, op))
		} else {
			self.run(vec![op])
		}
	}

	pub fn start_layer(
		&mut self,
		kind: Kind,
		floating: bool,
		name: Option<String>,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::NewLayer {
			kind,
			floating,
			name,
			at: now,
			finished: false,
		}])
	}

	pub fn change_state(
		&mut self,
		layer: LayerId,
		applied: bool,
		shown: bool,
	) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::SetState {
			layer,
			applied,
			shown,
		}])
	}

	/// Gives a layer another name, or without one, the time it was started for a label.
	pub fn rename_layer(
		&mut self,
		layer: LayerId,
		name: Option<String>,
	) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Rename { layer, name }])
	}

	// spec: REV#reverts
	pub fn revert_area(
		&mut self,
		layer: LayerId,
		area: usize,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		let revert = Op::Revert {
			layer,
			area,
			at: now,
		};
		self.run(self.transformation_layer_first(now, false, revert))
	}

	pub fn fork_preview(&mut self) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Fork])
	}

	pub fn exit_preview(&mut self) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::LeavePreview])
	}

	pub fn undo_edit(&mut self) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Undo])
	}

	pub fn redo_edit(&mut self) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Redo])
	}
}
