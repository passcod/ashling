use ashling_core::Kind;

use crate::{Doc, pairs};

// spec: LYR#transformation-areas
#[test]
fn each_transformation_keeps_input_and_output_through_every_state() {
	let mut d = Doc::with("abc def ghi jkl");
	let l = d.named("edits");
	d.declare("abc", Some("ABC"));
	d.declare("def", Some(""));
	let at = d.find("jkl");
	d.type_at(at, at, "XYZ ");
	let expected = pairs(&[("abc", "ABC"), ("def", ""), ("", "XYZ ")]);
	for state in [0, 1, 2, 3, 2] {
		d.set(l, state);
		assert_eq!(d.areas(l), expected, "state {state}");
		let text = if state < 2 {
			"abc def ghi jkl"
		} else {
			"ABC  ghi XYZ jkl"
		};
		assert_eq!(d.text(), text, "state {state}");
	}
}

// spec: LYR#merging-within-a-layer
#[test]
fn touching_transformation_areas_merge() {
	let mut d = Doc::with("abcdef");
	let l = d.named("edits");
	d.declare("abc", Some("X"));
	d.declare("def", Some("Y"));
	assert_eq!(d.areas(l), pairs(&[("abcdef", "XY")]));
}

// spec: LYR#merging-within-a-layer
#[test]
fn touching_classification_areas_merge() {
	let mut d = Doc::with("abcdef ghi");
	let c = d.layer(Kind::Classification, false);
	d.declare("abc", None);
	d.declare("def", None);
	assert_eq!(d.areas(c), pairs(&[("abcdef", "abcdef")]));
}

// spec: LYR#merging-within-a-layer
#[test]
fn areas_of_different_layers_stay_separate() {
	let mut d = Doc::with("abc");
	let l1 = d.named("one");
	d.replace("abc", "XYZ");
	let l2 = d.named("two");
	d.replace("XYZ", "Q");
	assert_eq!(d.areas(l1), pairs(&[("abc", "XYZ")]));
	assert_eq!(d.areas(l2), pairs(&[("XYZ", "Q")]));
}

// spec: LYR#areas
#[test]
fn typing_around_and_inside_a_lower_area_keeps_it_on_its_text() {
	let mut d = Doc::with("abc");
	let l1 = d.named("one");
	d.replace("b", "BB");
	d.named("two");
	d.type_at(0, 0, "1");
	d.type_at(3, 3, "2");
	d.type_at(6, 6, "3");
	d.shown(l1, true);
	assert_eq!(d.text(), "1aB2Bc3");
	assert_eq!(d.areas(l1), pairs(&[("b", "BB")]));
	let marks: Vec<(usize, usize)> = d
		.view()
		.marks
		.iter()
		.filter(|m| m.layer == l1)
		.map(|m| (m.from, m.to))
		.collect();
	assert_eq!(marks, [(2, 3), (4, 5)]);
}
