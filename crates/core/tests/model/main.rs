//! Scenarios from the layered editor test cases, driving the model directly.

use ashling_core::{Document, Kind, LayerId, Op, Side, View};

mod branches;
mod document;
mod editing;
mod formatting;
mod layers;
mod properties;
mod reverting;
mod stack;
mod states;

const START: u64 = 1_800_000_000_000;

/// A document with an injected clock and the operations logged so far.
struct Doc {
	doc: Document,
	now: u64,
	log: Vec<Op>,
}

impl Doc {
	fn new() -> Self {
		Self {
			doc: Document::new(),
			now: START,
			log: Vec::new(),
		}
	}

	/// A document whose first layer typed `text`.
	fn with(text: &str) -> Self {
		let mut d = Self::new();
		d.type_at(0, 0, text);
		d
	}

	fn log(&mut self, ops: Vec<Op>) {
		self.log.extend(ops);
	}

	fn tick(&mut self, ms: u64) {
		self.now += ms;
	}

	fn type_at(&mut self, from: usize, to: usize, text: &str) {
		self.type_side(from, to, text, None);
	}

	fn type_side(&mut self, from: usize, to: usize, text: &str, side: Option<Side>) {
		self.tick(10);
		let ops = self
			.doc
			.type_change(from, to, text, self.now, side)
			.expect("change accepted");
		self.log(ops);
	}

	/// Replaces the first occurrence of `old` with `new`, as typing would.
	fn replace(&mut self, old: &str, new: &str) {
		let from = self.find(old);
		self.type_at(from, from + old.chars().count(), new);
	}

	fn find(&self, needle: &str) -> usize {
		let text = self.text();
		let byte = text
			.find(needle)
			.unwrap_or_else(|| panic!("{needle:?} in {text:?}"));
		text[..byte].chars().count()
	}

	fn span(&self, needle: &str) -> (usize, usize) {
		let from = self.find(needle);
		(from, from + needle.chars().count())
	}

	fn declare(&mut self, needle: &str, output: Option<&str>) {
		let (from, to) = self.span(needle);
		self.tick(10);
		let ops = self
			.doc
			.declare_area(from, to, None, output, self.now)
			.expect("declared");
		self.log(ops);
	}

	fn declare_in(&mut self, layer: LayerId, needle: &str) {
		let (from, to) = self.span(needle);
		self.tick(10);
		let ops = self
			.doc
			.declare_area(from, to, Some(layer), None, self.now)
			.expect("declared");
		self.log(ops);
	}

	fn layer(&mut self, kind: Kind, floating: bool) -> LayerId {
		self.tick(10);
		let ops = self
			.doc
			.start_layer(kind, floating, None, self.now)
			.expect("layer started");
		self.log(ops);
		self.top()
	}

	fn named(&mut self, name: &str) -> LayerId {
		self.tick(10);
		let ops = self
			.doc
			.start_layer(Kind::Transformation, false, Some(name.into()), self.now)
			.expect("layer started");
		self.log(ops);
		self.top()
	}

	fn top(&self) -> LayerId {
		self.doc.active_layer().expect("a layer")
	}

	fn floating_top(&self) -> LayerId {
		*self.doc.stack().last().expect("a layer")
	}

	/// Puts a transformation layer in one of the four states of LST.
	fn set(&mut self, layer: LayerId, state: u8) {
		let (applied, shown) = match state {
			0 => (false, false),
			1 => (false, true),
			2 => (true, true),
			3 => (true, false),
			_ => unreachable!(),
		};
		let ops = self
			.doc
			.change_state(layer, applied, shown)
			.expect("state changed");
		self.log(ops);
	}

	fn shown(&mut self, layer: LayerId, shown: bool) {
		let applied = self.doc.state(layer).applied;
		let ops = self
			.doc
			.change_state(layer, applied, shown)
			.expect("state changed");
		self.log(ops);
	}

	fn leave(&mut self) {
		let ops = self.doc.exit_preview().expect("left preview");
		self.log(ops);
	}

	fn fork(&mut self) {
		let ops = self.doc.fork_preview().expect("forked");
		self.log(ops);
	}

	fn revert(&mut self, layer: LayerId, area: usize) {
		self.tick(10);
		let ops = self
			.doc
			.revert_area(layer, area, self.now)
			.expect("reverted");
		self.log(ops);
	}

	fn undo(&mut self) {
		let ops = self.doc.undo_edit().expect("undone");
		self.log(ops);
	}

	fn redo(&mut self) {
		let ops = self.doc.redo_edit().expect("redone");
		self.log(ops);
	}

	fn view(&self) -> View {
		self.doc.view()
	}

	fn text(&self) -> String {
		self.view().text
	}

	/// The layer's areas as (input, output) pairs.
	fn areas(&self, layer: LayerId) -> Vec<(String, String)> {
		self.view()
			.layers
			.into_iter()
			.find(|l| l.id == layer)
			.expect("layer in view")
			.areas
			.into_iter()
			.map(|a| (a.input, a.output))
			.collect()
	}

	fn replayed(&self) -> Document {
		Document::replay(&self.log).expect("log replays")
	}
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
	list.iter()
		.map(|(i, o)| (i.to_string(), o.to_string()))
		.collect()
}
