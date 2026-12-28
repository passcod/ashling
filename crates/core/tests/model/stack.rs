use std::collections::BTreeSet;

use ashling_core::{Hidden, Kind, Refusal};

use crate::{Doc, pairs};

// spec: DOC#text
#[test]
fn a_new_document_is_empty_and_every_character_comes_from_an_area() {
	let mut d = Doc::new();
	assert_eq!(d.text(), "");
	assert!(d.doc.stack().is_empty());
	d.type_at(0, 0, "hello world");
	d.named("two");
	d.replace("world", "there");
	d.type_at(0, 0, "Oh, ");
	for layer in d.doc.stack().to_vec() {
		d.shown(layer, true);
	}
	let view = d.view();
	let covered: BTreeSet<usize> = view.marks.iter().flat_map(|m| m.from..m.to).collect();
	let all: BTreeSet<usize> = (0..view.text.chars().count()).collect();
	assert_eq!(covered, all);
}

// spec: STK#stack
#[test]
fn a_layer_applies_to_the_layers_below_in_their_current_states() {
	let mut d = Doc::with("hello world");
	let l0 = d.top();
	d.named("two");
	d.type_at(11, 11, "!");
	assert_eq!(d.text(), "hello world!");
	d.set(l0, 0);
	assert_eq!(d.text(), "!");
	assert!(d.view().hidden.is_empty());
}

// spec: STK#active-layer
#[test]
fn adding_to_a_layer_other_than_the_active_one_is_refused() {
	let mut d = Doc::with("hello world");
	let l0 = d.top();
	let c = d.layer(Kind::Classification, false);
	d.named("top");
	let now = d.now;
	for layer in [l0, c] {
		assert_eq!(
			d.doc.declare_area(0, 5, Some(layer), None, now),
			Err(Refusal::NotActive)
		);
		assert_eq!(
			d.doc.declare_area(0, 5, Some(layer), Some("x"), now),
			Err(Refusal::NotActive)
		);
	}
}

// spec: STK#floating-classification-layers
#[test]
fn new_layers_go_beneath_floating_ones_and_fixed_ones_keep_their_place() {
	let mut d = Doc::with("text");
	let l0 = d.top();
	d.layer(Kind::Classification, true);
	let f = d.floating_top();
	let t1 = d.named("t1");
	let c = d.layer(Kind::Classification, false);
	let t2 = d.named("t2");
	assert_eq!(d.doc.stack(), [l0, t1, c, t2, f]);
	assert_eq!(d.doc.active_layer(), Some(t2));
}

// spec: STK#floating-classification-layers
#[test]
fn a_floating_area_keeps_marking_its_text_as_it_is_edited() {
	let mut d = Doc::with("I said hi. A note.");
	d.layer(Kind::Classification, true);
	let f = d.floating_top();
	d.declare_in(f, "A note.");
	d.replace("note", "remark");
	assert_eq!(d.areas(f), pairs(&[("A remark.", "A remark.")]));
	d.named("later");
	d.replace("A ", "One ");
	d.replace("I said", "She said");
	assert_eq!(d.areas(f), pairs(&[("One remark.", "One remark.")]));
}

// spec: STK#overlap
#[test]
fn bordering_a_removal_does_not_overlap_it_but_spanning_across_does() {
	let mut d = Doc::with("abcdef");
	let l1 = d.named("removal");
	d.replace("cd", "");
	d.named("ends at it");
	d.replace("ab", "X");
	d.named("starts at it");
	d.replace("ef", "Y");
	d.set(l1, 0);
	assert!(d.view().hidden.is_empty());
	assert_eq!(d.text(), "XcdY");

	let mut d = Doc::with("abcdef");
	let l1 = d.named("removal");
	d.replace("cd", "");
	d.named("spans");
	d.replace("be", "X");
	d.set(l1, 0);
	assert_eq!(d.view().hidden, [Hidden { at: 1, size: 1 }]);
	assert_eq!(d.text(), "af");
}

// spec: STK#overlap
#[test]
fn an_insertion_overlaps_nothing_below_it() {
	let mut d = Doc::with("abcdef");
	let l1 = d.named("removal");
	d.replace("cd", "");
	d.named("insertion");
	d.type_at(2, 2, "Q");
	d.set(l1, 0);
	assert!(d.view().hidden.is_empty());
	assert_eq!(d.text(), "abcdQef");
}

// spec: STK#floating-classification-layers
#[test]
fn a_floating_area_overlaps_nothing_below_it() {
	let mut d = Doc::with("hello world");
	let l0 = d.top();
	d.layer(Kind::Classification, true);
	let f = d.floating_top();
	d.declare_in(f, "world");
	d.set(l0, 0);
	assert!(d.view().hidden.is_empty());
	assert_eq!(d.text(), "");

	let mut d = Doc::with("hello world");
	let l0 = d.top();
	d.layer(Kind::Classification, false);
	d.declare("world", None);
	d.set(l0, 0);
	assert_eq!(d.view().hidden, [Hidden { at: 0, size: 5 }]);
}

// spec: STK#overlap
#[test]
fn an_unapplied_layer_overlaps_nothing_below_it() {
	let mut d = Doc::with("abc");
	let l1 = d.named("one");
	d.replace("b", "B");
	let l2 = d.named("two");
	d.replace("B", "β");
	d.set(l2, 0);
	d.set(l1, 0);
	assert!(d.view().hidden.is_empty());
	assert_eq!(d.text(), "abc");
}

// spec: STK#computability
#[test]
fn unapplying_a_free_layer_equals_the_stack_without_it() {
	let mut d = Doc::with("one two three");
	let l1 = d.named("one");
	d.replace("two", "2");
	d.named("two");
	d.replace("three", "3");
	d.set(l1, 0);
	assert!(d.view().hidden.is_empty());

	let mut without = Doc::with("one two three");
	without.named("two");
	without.replace("three", "3");
	assert_eq!(d.text(), without.text());
}

// spec: STK#computability
#[test]
fn an_overlapped_area_is_hidden_and_a_free_one_computed() {
	let mut d = Doc::with("aaa bbb ccc");
	let l1 = d.named("caps");
	d.replace("aaa", "AAA");
	d.replace("ccc", "CCC");
	d.named("over");
	d.replace("AAA", "x");
	d.set(l1, 0);
	// The overlapped output and what was written over it are hidden; the input it replaced is
	// not overlapped, so it shows.
	assert_eq!(d.view().hidden, [Hidden { at: 3, size: 1 }]);
	assert_eq!(d.text(), "aaa bbb ccc");
}

// spec: STK#computability
#[test]
fn a_partly_overlapped_area_is_computed_in_its_free_spans() {
	let mut d = Doc::with("abc def");
	let l1 = d.named("one");
	d.replace("abc", "xyz");
	d.named("two");
	d.replace("yz d", "Q");
	assert_eq!(d.text(), "xQef");
	d.set(l1, 0);
	assert_eq!(d.view().hidden, [Hidden { at: 3, size: 1 }]);
	assert_eq!(d.text(), "abcef");
}
