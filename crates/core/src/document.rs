use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::{
	atoms::{AtomId, Atoms},
	format::Definition,
	layer::{Bounds, Content, Kind, Layer, LayerId},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BranchId(pub u32);

/// A layer's state in a branch. Classification layers are always applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
	pub applied: bool,
	pub shown: bool,
	/// Whether markings were shown when the layer was last unapplied, to restore on leaving a
	/// preview.
	pub shown_before: bool,
}

impl State {
	// spec: LST#initial-states
	pub(crate) fn initial(kind: Kind) -> Self {
		let shown = kind == Kind::Classification;
		Self {
			applied: true,
			shown,
			shown_before: shown,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkOrigin {
	pub branch: BranchId,
	pub left_out: Vec<LayerId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
	pub id: BranchId,
	pub parent: Option<ForkOrigin>,
	/// Bottom to top. Floating classification layers are always last.
	pub stack: Vec<LayerId>,
	pub states: BTreeMap<LayerId, State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
	/// The document is showing a preview, so it can't be edited.
	NotEditable,
	OutOfRange,
	Empty,
	/// Only the active layer and floating classification layers can be added to.
	NotActive,
	NoSuchLayer,
	NoSuchArea,
	WrongKind,
	/// There is no active layer, or it is a classification layer: a transformation layer must be
	/// started first.
	NeedsTransformationLayer,
	NothingToRevert,
	NothingUnapplied,
	NothingToUndo,
	NothingToRedo,
	PartlyComputable,
	NoSuchStyle,
	/// Another style has that name.
	NameTaken,
	/// The author changed it, or it isn't what it was.
	Changed,
}

impl fmt::Display for Refusal {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::NotEditable => "the document can't be edited while a layer is unapplied",
			Self::OutOfRange => "the range is outside the text",
			Self::Empty => "the change changes nothing",
			Self::NotActive => "only the active layer can be added to",
			Self::NoSuchLayer => "no such layer in the active branch",
			Self::NoSuchArea => "no such area",
			Self::WrongKind => "the layer is of the wrong kind for this",
			Self::NeedsTransformationLayer => "a transformation layer must be started first",
			Self::NothingToRevert => "no part of the area is free to revert",
			Self::NothingUnapplied => "no layer is unapplied",
			Self::NothingToUndo => "nothing to undo",
			Self::NothingToRedo => "nothing to redo",
			Self::PartlyComputable => "the projection is only partly computable",
			Self::NoSuchStyle => "no such style",
			Self::NameTaken => "another style has that name",
			Self::Changed => "it was changed since",
		})
	}
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
	pub(crate) atoms: Atoms,
	pub(crate) layers: Vec<Layer>,
	pub(crate) branches: Vec<Branch>,
	pub(crate) active: BranchId,
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub(crate) style: BTreeMap<String, String>,
	/// Every named style ever defined, in the places text refers to them by.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub(crate) styles: Vec<Definition>,
}

impl Default for Document {
	fn default() -> Self {
		Self::new()
	}
}

impl Document {
	// spec: DOC#text
	pub fn new() -> Self {
		Self {
			atoms: Atoms::default(),
			layers: Vec::new(),
			branches: vec![Branch {
				id: BranchId(0),
				parent: None,
				stack: Vec::new(),
				states: BTreeMap::new(),
			}],
			active: BranchId(0),
			style: BTreeMap::new(),
			styles: Vec::new(),
		}
	}

	pub fn active_branch(&self) -> &Branch {
		&self.branches[self.active.0 as usize]
	}

	pub(crate) fn active_branch_mut(&mut self) -> &mut Branch {
		&mut self.branches[self.active.0 as usize]
	}

	pub fn branches(&self) -> &[Branch] {
		&self.branches
	}

	pub fn layer(&self, id: LayerId) -> &Layer {
		&self.layers[id.0 as usize]
	}

	pub(crate) fn layer_mut(&mut self, id: LayerId) -> &mut Layer {
		&mut self.layers[id.0 as usize]
	}

	pub(crate) fn add_layer(&mut self, make: impl FnOnce(LayerId) -> Layer) -> LayerId {
		let id = LayerId(self.layers.len() as u32);
		self.layers.push(make(id));
		id
	}

	/// The active branch's layers, bottom to top.
	pub fn stack(&self) -> &[LayerId] {
		&self.active_branch().stack
	}

	pub fn state(&self, layer: LayerId) -> State {
		self.active_branch()
			.states
			.get(&layer)
			.copied()
			.unwrap_or_else(|| State::initial(self.layer(layer).content.kind()))
	}

	// spec: STK#active-layer
	pub fn active_layer(&self) -> Option<LayerId> {
		self.stack()
			.iter()
			.rev()
			.copied()
			.find(|&l| !self.layer(l).content.is_floating())
	}

	// spec: EDT#editability
	pub fn is_editable(&self) -> bool {
		self.stack().iter().all(|&l| self.state(l).applied)
	}

	pub(crate) fn ctx(&self, all_applied: bool) -> Ctx<'_> {
		Ctx::new(self, self.active_branch(), all_applied)
	}
}

/// A derived area of a transformation or fixed classification layer. For a fixed classification
/// area, `input` is the text it marks and `output` is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Area {
	pub input: Vec<AtomId>,
	pub output: Vec<AtomId>,
}

impl Area {
	/// The global index range of the input, where the area's zero-width position lies when its
	/// output is empty.
	pub fn input_block(&self, atoms: &Atoms) -> Option<(usize, usize)> {
		let first = self.input.first()?;
		let last = self.input.last()?;
		Some((atoms.index(*first), atoms.index(*last)))
	}

	pub fn extent(&self, atoms: &Atoms) -> Option<(usize, usize)> {
		let ix = self
			.input
			.iter()
			.chain(&self.output)
			.map(|&a| atoms.index(a));
		let (mut lo, mut hi) = (usize::MAX, 0);
		for i in ix {
			lo = lo.min(i);
			hi = hi.max(i);
		}
		(lo <= hi).then_some((lo, hi))
	}
}

/// A branch's stack resolved against the atoms: who created and removed each atom, and which
/// layers are applied.
pub(crate) struct Ctx<'a> {
	pub atoms: &'a Atoms,
	pub layers: Vec<&'a Layer>,
	pub applied: Vec<bool>,
	pub shown: Vec<bool>,
	creator: Vec<Option<usize>>,
	remover: Vec<Option<usize>>,
}

impl<'a> Ctx<'a> {
	fn new(doc: &'a Document, branch: &'a Branch, all_applied: bool) -> Self {
		let layers: Vec<&Layer> = branch.stack.iter().map(|&l| doc.layer(l)).collect();
		let state = |l: &Layer| branch.states[&l.id];
		let applied = layers
			.iter()
			.map(|l| all_applied || state(l).applied)
			.collect();
		let shown = layers.iter().map(|l| state(l).shown).collect();
		let mut creator = vec![None; doc.atoms.len()];
		let mut remover = vec![None; doc.atoms.len()];
		for (i, layer) in layers.iter().enumerate() {
			if let Content::Transformation { removed, created } = &layer.content {
				for a in created {
					creator[a.ix()] = Some(i);
				}
				for a in removed {
					remover[a.ix()] = Some(i);
				}
			}
		}
		Self {
			atoms: &doc.atoms,
			layers,
			applied,
			shown,
			creator,
			remover,
		}
	}

	pub fn creator(&self, a: AtomId) -> Option<usize> {
		self.creator[a.ix()]
	}

	pub fn remover(&self, a: AtomId) -> Option<usize> {
		self.remover[a.ix()]
	}

	/// Whether the atom is in the text layer `i` applies to, with every layer applied.
	pub fn beneath_visible(&self, a: AtomId, i: usize) -> bool {
		self.creator(a).is_some_and(|c| c < i) && self.remover(a).is_none_or(|r| r >= i)
	}

	/// Whether the atom is in the projection with the layers' states, before hiding
	/// uncomputable spans.
	pub fn visible(&self, a: AtomId) -> bool {
		self.creator(a).is_some_and(|c| self.applied[c])
			&& self.remover(a).is_none_or(|r| !self.applied[r])
	}

	pub fn floating(&self, i: usize) -> bool {
		self.layers[i].content.is_floating()
	}

	pub fn kind(&self, i: usize) -> Kind {
		self.layers[i].content.kind()
	}

	pub fn active(&self) -> Option<usize> {
		(0..self.layers.len()).rev().find(|&i| !self.floating(i))
	}

	pub fn index_of(&self, layer: LayerId) -> Option<usize> {
		self.layers.iter().position(|l| l.id == layer)
	}

	/// Global indices of the atoms in the projection with every layer applied.
	pub fn visible_indices(&self) -> Vec<usize> {
		self.atoms
			.order()
			.iter()
			.enumerate()
			.filter(|(_, a)| self.visible(**a))
			.map(|(i, _)| i)
			.collect()
	}

	// spec: LYR#merging-within-a-layer
	/// The areas of a transformation or fixed classification layer: the maximal runs of atoms it
	/// edited in the text beneath it, where atoms outside that text separate nothing.
	pub fn areas(&self, i: usize) -> Vec<Area> {
		let layer = &self.layers[i].content;
		let mut areas = Vec::new();
		let mut current: Option<Area> = None;
		for &a in self.atoms.order() {
			let (input, output) = match layer {
				Content::Transformation { .. } if self.remover(a) == Some(i) => (true, false),
				Content::Transformation { .. } if self.creator(a) == Some(i) => (false, true),
				Content::Fixed { marked } if marked.contains(&a) && self.beneath_visible(a, i) => {
					(true, false)
				}
				Content::Floating { .. } => return Vec::new(),
				_ if self.beneath_visible(a, i) => (false, false),
				_ => continue,
			};
			if !input && !output {
				areas.extend(current.take());
				continue;
			}
			let area = current.get_or_insert_with(|| Area {
				input: Vec::new(),
				output: Vec::new(),
			});
			if input {
				area.input.push(a);
			} else {
				area.output.push(a);
			}
		}
		areas.extend(current);
		areas
	}

	/// A floating layer's areas with the atoms each currently covers in the projection.
	pub fn floating_areas(&self, i: usize) -> Vec<(Bounds, Vec<AtomId>)> {
		let Content::Floating { areas } = &self.layers[i].content else {
			return Vec::new();
		};
		areas
			.iter()
			.map(|b| {
				let (s, e) = (self.atoms.index(b.start), self.atoms.index(b.end));
				let atoms = self.atoms.order()[s..=e]
					.iter()
					.copied()
					.filter(|&a| self.visible(a))
					.collect();
				(*b, atoms)
			})
			.collect()
	}

	// spec: STK#overlap
	/// Whether the area's range spans across the global index block `[lo, hi]`, where a lower
	/// area's input lies. Starting or ending at it is not spanning across it.
	pub fn spans_across(&self, area: &Area, (lo, hi): (usize, usize)) -> bool {
		area.input_block(self.atoms)
			.is_some_and(|(s, e)| s < lo && e > hi)
	}
}
