use serde::{Deserialize, Serialize};

/// A character's permanent identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AtomId(pub u32);

impl AtomId {
	pub(crate) fn ix(self) -> usize {
		self.0 as usize
	}
}

/// Every character ever inserted in a document, across all its branches, in one total order.
///
/// Deleted characters are never dropped: they stay in the order as positions that areas, history
/// and other branches can still refer to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Atoms {
	chars: Vec<char>,
	order: Vec<AtomId>,
	index: Vec<usize>,
}

impl Atoms {
	pub fn len(&self) -> usize {
		self.order.len()
	}

	pub fn char(&self, atom: AtomId) -> char {
		self.chars[atom.ix()]
	}

	pub fn index(&self, atom: AtomId) -> usize {
		self.index[atom.ix()]
	}

	pub fn at(&self, index: usize) -> AtomId {
		self.order[index]
	}

	pub fn order(&self) -> &[AtomId] {
		&self.order
	}

	pub fn text(&self, atoms: impl IntoIterator<Item = AtomId>) -> String {
		atoms.into_iter().map(|a| self.char(a)).collect()
	}

	/// Creates one atom per character of `text` and places them, in order, before the atom
	/// currently at `slot` (or at the end when `slot` is the length).
	pub fn insert(&mut self, slot: usize, text: &str) -> Vec<AtomId> {
		let first = self.chars.len() as u32;
		self.chars.extend(text.chars());
		let new: Vec<AtomId> = (first..self.chars.len() as u32).map(AtomId).collect();
		self.order.splice(slot..slot, new.iter().copied());
		self.index.resize(self.chars.len(), 0);
		for (i, atom) in self.order.iter().enumerate().skip(slot) {
			self.index[atom.ix()] = i;
		}
		new
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn insert_keeps_order_and_index() {
		let mut atoms = Atoms::default();
		let ab = atoms.insert(0, "ab");
		let x = atoms.insert(1, "x");
		assert_eq!(atoms.text(atoms.order().to_vec()), "axb");
		assert_eq!(atoms.index(ab[1]), 2);
		assert_eq!(atoms.index(x[0]), 1);
	}
}
