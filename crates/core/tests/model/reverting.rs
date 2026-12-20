use ashling_core::{Refusal, RevertRecord};

use crate::{Doc, pairs};

fn cat_to_dog() -> (Doc, ashling_core::LayerId) {
	let mut d = Doc::with("the cat sat");
	let l1 = d.named("edits");
	d.replace("cat", "dog");
	(d, l1)
}

// spec: REV#reverts
#[test]
fn reverting_a_replacement_restores_its_input_in_the_active_layer() {
	let (mut d, l1) = cat_to_dog();
	let l2 = d.named("reverts");
	d.revert(l1, 0);
	assert_eq!(d.text(), "the cat sat");
	assert_eq!(d.areas(l1), pairs(&[("cat", "dog")]));
	assert_eq!(d.areas(l2), pairs(&[("dog", "cat")]));
}

// spec: REV#reverts
#[test]
fn reverting_a_revert_restores_the_replacement() {
	let (mut d, l1) = cat_to_dog();
	let l2 = d.named("reverts");
	d.revert(l1, 0);
	d.revert(l2, 0);
	assert_eq!(d.text(), "the dog sat");
	assert_eq!(d.areas(l1), pairs(&[("cat", "dog")]));
}

// spec: REV#reverts
#[test]
fn reverting_a_partly_overlapped_area_reverts_only_its_free_spans() {
	let mut d = Doc::with("the cat sat");
	let l1 = d.named("edits");
	d.declare("cat sat", Some("dog ran"));
	let l2 = d.named("later");
	d.replace("ran", "slept");
	d.named("reverts");
	d.revert(l1, 0);
	// A replacement removes its input and inserts its output: the removal is free, so the input
	// comes back; of the output, only "dog " is free and removed.
	assert_eq!(d.areas(l2), pairs(&[("ran", "slept")]));
	assert_eq!(d.text(), "the cat satslept");
	assert_eq!(d.areas(l1), pairs(&[("cat sat", "dog ran")]));
}

// spec: REV#reverts
#[test]
fn reverting_a_removal_restores_it() {
	let mut d = Doc::with("I, um, think so");
	let filler = d.named("filler");
	d.declare(", um,", Some(""));
	d.named("reverts");
	d.revert(filler, 0);
	assert_eq!(d.text(), "I, um, think so");
}

// spec: REV#reverts
#[test]
fn a_revert_records_the_area_it_reverts() {
	let (mut d, l1) = cat_to_dog();
	let l2 = d.named("reverts");
	d.revert(l1, 0);
	let view = d.view();
	let layer = view.layers.iter().find(|l| l.id == l2).expect("layer");
	assert_eq!(
		layer.areas[0].reverts,
		[RevertRecord {
			layer: l1,
			area: 0,
			input: "cat".into(),
			output: "dog".into(),
		}]
	);
}

// spec: REV#reverts
#[test]
fn reverting_during_a_preview_is_refused() {
	let (mut d, l1) = cat_to_dog();
	let l0 = d.doc.stack()[0];
	d.set(l0, 1);
	let now = d.now;
	assert_eq!(d.doc.revert_area(l1, 0, now), Err(Refusal::NotEditable));
}
