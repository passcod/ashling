use serde::{Deserialize, Serialize};

use crate::{
	document::{Document, Refusal},
	edit::Side,
	layer::{Kind, LayerId},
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
	/// A change that puts in text classified where it was copied from, and so doesn't take on the
	/// classifications of what it replaces.
	Paste {
		from: usize,
		to: usize,
		text: String,
		at: u64,
		side: Option<Side>,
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
	SetState {
		layer: LayerId,
		applied: bool,
		shown: bool,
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
			Op::Paste {
				from,
				to,
				text,
				at,
				side,
			} => self.put(*from, *to, text, *at, *side),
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
		let change = Op::Change {
			from,
			to,
			text: text.to_owned(),
			at: now,
			side,
		};
		self.run(self.transformation_layer_first(now, true, change))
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
