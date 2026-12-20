use ashling_core::{IDLE, Kind, Refusal, Side};

use crate::{Doc, pairs};

fn mary() -> (Doc, ashling_core::LayerId) {
	let mut d = Doc::with("Mary had a little lamb");
	let l = d.named("edits");
	(d, l)
}

// spec: EDT#typing
#[test]
fn mary_had_a_little_lamb() {
	let (mut d, l) = mary();
	d.replace("r", "dd");
	assert_eq!(d.text(), "Maddy had a little lamb");
	assert_eq!(d.areas(l), pairs(&[("r", "dd")]));
	d.replace("ddy", "deleine");
	d.replace("little", "small");
	assert_eq!(d.text(), "Madeleine had a small lamb");
	assert_eq!(d.areas(l), pairs(&[("ry", "deleine"), ("little", "small")]));
	d.replace("lamb", "sheep");
	assert_eq!(
		d.areas(l),
		pairs(&[("ry", "deleine"), ("little", "small"), ("lamb", "sheep")])
	);
	let space = d.find(" sheep");
	d.type_at(space, space + 1, "");
	d.type_at(space, space, " ");
	assert_eq!(d.text(), "Madeleine had a small sheep");
	assert_eq!(
		d.areas(l),
		pairs(&[("ry", "deleine"), ("little lamb", "small sheep")])
	);
}

// spec: EDT#typing
#[test]
fn grouping_depends_only_on_positions() {
	let (mut a, la) = mary();
	a.replace("ry", "deleine");
	a.replace("little lamb", "small sheep");

	let (mut b, lb) = mary();
	// Character by character, out of order, with pauses just under the idle hour.
	let at = b.find("lamb") + 4;
	b.type_at(at, at, "sheep");
	b.tick(IDLE - 100);
	b.replace("lamb", "");
	b.replace("y", "");
	let at = b.find("ar");
	for (i, c) in "deleine".chars().enumerate() {
		b.type_at(at + 1 + i, at + 1 + i, &c.to_string());
		b.tick(IDLE / 2);
	}
	b.replace("r", "");
	b.replace("little ", "");
	let at = b.find("sheep");
	b.type_at(at, at, "small ");
	assert_eq!(b.text(), a.text());
	assert_eq!(b.areas(lb), a.areas(la));
	assert_eq!(b.doc.stack().len(), 2);
}

// spec: EDT#typing
#[test]
fn typing_over_a_classification_layer_starts_a_transformation_layer() {
	let mut d = Doc::with("hello");
	let c = d.layer(Kind::Classification, false);
	d.type_at(5, 5, "!");
	let stack = d.doc.stack();
	assert_eq!(stack.len(), 3);
	assert_eq!(stack[1], c);
	let top = d.top();
	assert_ne!(top, c);
	assert_eq!(d.areas(top), pairs(&[("", "!")]));
}

// spec: EDT#new-layers
#[test]
fn typing_after_an_idle_hour_starts_a_new_layer() {
	let mut d = Doc::with("a");
	let first = d.top();
	d.tick(IDLE - 11);
	d.type_at(1, 1, "b");
	assert_eq!(d.top(), first);
	d.tick(IDLE - 10);
	d.type_at(2, 2, "c");
	assert_ne!(d.top(), first);
	assert_eq!(d.areas(d.top()), pairs(&[("", "c")]));
}

// spec: EDT#new-layers
#[test]
fn unnamed_layers_are_labelled_with_their_start_time() {
	let mut d = Doc::new();
	d.now = 1_800_000_000_000 - 10;
	let l = d.layer(Kind::Transformation, false);
	let named = d.named("cleanup");
	let labels: Vec<_> = d.view().layers.iter().map(|l| l.label.clone()).collect();
	assert_eq!(labels, ["2027-01-15 08:00 UTC", "cleanup"]);
	assert_eq!(d.doc.stack(), [l, named]);
}

// spec: EDT#new-layers
// spec: DOC#keeping-the-document
#[test]
fn replaying_the_log_starts_no_new_layer() {
	let mut d = Doc::with("a");
	d.tick(IDLE);
	d.type_at(1, 1, "b");
	assert_eq!(d.doc.stack().len(), 2);
	let replayed = d.replayed();
	assert_eq!(replayed.stack().len(), 2);
	assert_eq!(replayed, d.doc);
}

fn reference() -> (Doc, ashling_core::LayerId) {
	let mut d = Doc::with("Mary had a little lamb. A classic reference.");
	d.layer(Kind::Classification, true);
	let f = d.floating_top();
	d.declare_in(f, " A classic reference.");
	(d, f)
}

// spec: EDT#cursor-at-a-floating-boundary
#[test]
fn inserting_at_a_floating_boundary_goes_on_the_chosen_side() {
	let (mut d, f) = reference();
	let at = d.find(" A classic");
	assert!(d.view().boundaries.iter().any(|b| b.at == at && b.start));
	d.type_side(at, at, "X", Some(Side::After));
	assert_eq!(d.areas(f)[0].0, "X A classic reference.");

	let (mut d, f) = reference();
	d.type_side(at, at, "X", Some(Side::Before));
	assert_eq!(d.areas(f)[0].0, " A classic reference.");
	assert_eq!(d.text(), "Mary had a little lamb.X A classic reference.");

	let (mut d, f) = reference();
	let end = d.text().chars().count();
	d.type_side(end, end, "!", Some(Side::Before));
	assert_eq!(d.areas(f)[0].0, " A classic reference.!");
	d.type_side(end + 1, end + 1, "?", Some(Side::After));
	assert_eq!(d.areas(f)[0].0, " A classic reference.!");

	// With the layer's markings hidden, the boundary can't be seen, so insertions land outside.
	let (mut d, f) = reference();
	d.shown(f, false);
	d.type_side(at, at, "X", Some(Side::After));
	assert_eq!(d.areas(f)[0].0, " A classic reference.");
}

// spec: EDT#undo-and-redo
#[test]
fn undo_and_redo_walk_the_active_layer() {
	let mut d = Doc::with("abc");
	let l0 = d.top();
	let l1 = d.named("edits");
	d.type_at(3, 3, "d");
	d.replace("a", "A");
	d.replace("Ab", "");
	assert_eq!(d.text(), "cd");
	d.undo();
	assert_eq!(d.text(), "Abcd");
	d.undo();
	d.undo();
	assert_eq!(d.text(), "abc");
	assert!(d.areas(l1).is_empty());
	assert_eq!(d.areas(l0), pairs(&[("", "abc")]));
	assert_eq!(d.doc.undo_edit(), Err(Refusal::NothingToUndo));
	d.redo();
	d.redo();
	d.redo();
	assert_eq!(d.text(), "cd");
	assert_eq!(d.doc.redo_edit(), Err(Refusal::NothingToRedo));
	d.undo();
	d.type_at(0, 0, "z");
	assert_eq!(d.doc.redo_edit(), Err(Refusal::NothingToRedo));
	assert_eq!(d.text(), "zAbcd");
}
