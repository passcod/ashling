use ashling_core::{Hidden, Kind, Refusal};

use crate::Doc;

fn marks_of(d: &Doc, layer: ashling_core::LayerId) -> Vec<(usize, usize)> {
	d.view()
		.marks
		.iter()
		.filter(|m| m.layer == layer)
		.map(|m| (m.from, m.to))
		.collect()
}

// spec: LST#transformation-layer-states
// spec: LST#markings
#[test]
fn filler_removal_in_each_state() {
	let mut d = Doc::with("I, um, think so");
	let filler = d.named("filler");
	d.declare(", um,", Some(""));
	for (state, text, marks) in [
		(0, "I, um, think so", vec![]),
		(1, "I, um, think so", vec![(1, 6)]),
		(2, "I think so", vec![(1, 1)]),
		(3, "I think so", vec![]),
	] {
		d.set(filler, state);
		assert_eq!(d.text(), text, "state {state}");
		assert_eq!(marks_of(&d, filler), marks, "state {state}");
	}
}

// spec: LST#initial-states
#[test]
fn only_new_classification_layers_start_marked() {
	let mut d = Doc::with("the cat sat");
	let typed = d.top();
	let named = d.named("edits");
	d.replace("cat", "dog");
	assert_eq!(d.view().marks, []);
	let fixed = d.layer(Kind::Classification, false);
	d.layer(Kind::Classification, true);
	let floating = d.floating_top();
	let states = [typed, named, fixed, floating].map(|l| {
		let state = d.doc.state(l);
		(state.applied, state.shown)
	});
	assert_eq!(
		states,
		[(true, false), (true, false), (true, true), (true, true)]
	);
}

// spec: LST#changing-states
#[test]
fn markings_never_change_the_projection() {
	let mut d = Doc::with("the quick brown fox");
	let l0 = d.top();
	let l1 = d.named("one");
	d.replace("quick", "slow");
	let l2 = d.named("two");
	d.replace("fox", "dog");
	d.set(l1, 0);
	for layer in [l0, l1, l2] {
		let before = d.view();
		let shown = d.doc.state(layer).shown;
		d.shown(layer, !shown);
		let after = d.view();
		assert_eq!(before.text, after.text);
		assert_eq!(before.hidden, after.hidden);
	}
}

/// Every combination of the two layers' effects, reached through either toggle order.
fn combinations(
	build: impl Fn() -> (Doc, [ashling_core::LayerId; 2]),
) -> Vec<(String, Vec<Hidden>)> {
	let mut results = Vec::new();
	for a in [true, false] {
		for b in [true, false] {
			let mut seen = Vec::new();
			for order in [[0, 1], [1, 0]] {
				let (mut d, layers) = build();
				for i in order {
					let applied = [a, b][i];
					d.set(layers[i], if applied { 2 } else { 0 });
				}
				seen.push((d.text(), d.view().hidden));
			}
			assert_eq!(seen[0], seen[1], "applied {a} {b}");
			results.push(seen.remove(0));
		}
	}
	results
}

// spec: STK#computability
#[test]
fn overlapping_layers_give_one_projection_per_combination() {
	let removal_inside_replacement = combinations(|| {
		let mut d = Doc::with("abcdef");
		let l1 = d.named("replace");
		d.declare("abcdef", Some("UVWXYZ"));
		let l2 = d.named("remove");
		d.declare("WX", Some(""));
		(d, [l1, l2])
	});
	assert_eq!(removal_inside_replacement[0], ("UVYZ".into(), vec![]));
	assert_eq!(removal_inside_replacement[1], ("UVWXYZ".into(), vec![]));
	assert_eq!(
		removal_inside_replacement[2],
		("abcdef".into(), vec![Hidden { at: 6, size: 0 }])
	);
	assert_eq!(removal_inside_replacement[3], ("abcdef".into(), vec![]));

	let replacement_across_removal = combinations(|| {
		let mut d = Doc::with("abcdef");
		let l1 = d.named("remove");
		d.declare("cd", Some(""));
		let l2 = d.named("replace");
		d.declare("abef", Some("Q"));
		(d, [l1, l2])
	});
	assert_eq!(replacement_across_removal[0], ("Q".into(), vec![]));
	assert_eq!(replacement_across_removal[1], ("abef".into(), vec![]));
	assert_eq!(
		replacement_across_removal[2],
		("".into(), vec![Hidden { at: 0, size: 1 }])
	);
	assert_eq!(replacement_across_removal[3], ("abcdef".into(), vec![]));
}

// spec: EDT#editability
// spec: LST#previews
#[test]
fn edits_are_refused_while_a_layer_is_unapplied() {
	let mut d = Doc::with("abc");
	let l0 = d.top();
	d.named("two");
	d.type_at(3, 3, "d");
	d.set(l0, 1);
	let now = d.now;
	assert_eq!(
		d.doc.type_change(0, 0, "x", now, None),
		Err(Refusal::NotEditable)
	);
	assert_eq!(
		d.doc.declare_area(0, 1, None, Some("x"), now),
		Err(Refusal::NotEditable)
	);
	assert_eq!(d.doc.undo_edit(), Err(Refusal::NotEditable));
	assert!(!d.view().editable);
}

// spec: LST#previews
#[test]
fn a_preview_reports_each_hidden_span_and_its_size() {
	let mut d = Doc::with("aa bb cc");
	let l1 = d.named("caps");
	d.replace("aa", "AA");
	d.replace("cc", "CC");
	d.named("over");
	d.replace("AA", "x");
	d.replace("CC", "yyy");
	d.set(l1, 0);
	assert_eq!(
		d.view().hidden,
		[Hidden { at: 2, size: 1 }, Hidden { at: 8, size: 3 }]
	);
	assert_eq!(d.text(), "aa bb cc");
}

// spec: LST#previews
#[test]
fn leaving_a_preview_restores_previous_states() {
	let mut d = Doc::with("one two three");
	let l1 = d.named("one");
	d.replace("two", "2");
	let l2 = d.named("two");
	d.replace("three", "3");
	d.set(l2, 2);
	let text = d.text();
	let stack = d.doc.stack().to_vec();
	d.set(l1, 0);
	d.set(l2, 1);
	assert_ne!(d.text(), text);
	d.leave();
	assert_eq!(d.text(), text);
	assert_eq!(d.doc.stack(), stack);
	let states = [l1, l2].map(|l| (d.doc.state(l).applied, d.doc.state(l).shown));
	assert_eq!(states, [(true, false), (true, true)]);
	assert_eq!(d.doc.branches().len(), 1);
	assert_eq!(d.doc.exit_preview(), Err(Refusal::NothingUnapplied));
}

// spec: LST#transformation-layer-states
#[test]
fn a_typed_layer_off_shows_the_text_before_it_and_on_marks_its_changes() {
	let mut d = Doc::with("the cat sat");
	let l1 = d.named("edits");
	d.replace("cat", "dog");
	d.type_at(11, 11, "!");
	d.set(l1, 2);
	assert_eq!(marks_of(&d, l1), [(4, 7), (11, 12)]);
	d.set(l1, 0);
	assert_eq!(d.text(), "the cat sat");
}
