use ashling_core::Refusal;

use crate::Doc;

fn three_layers() -> (Doc, [ashling_core::LayerId; 3]) {
	let mut d = Doc::with("one two three");
	let l0 = d.top();
	let l1 = d.named("one");
	d.replace("two", "2");
	let l2 = d.named("two");
	d.replace("three", "3");
	(d, [l0, l1, l2])
}

// spec: BRN#forking
#[test]
fn forking_without_a_free_layer_replays_everything_above() {
	let (mut d, [l0, l1, l2]) = three_layers();
	d.set(l1, 0);
	let preview = d.text();
	d.fork();
	assert_eq!(d.text(), preview);
	assert!(d.view().editable);
	let stack = d.doc.stack().to_vec();
	assert_eq!(stack.len(), 2);
	assert_eq!(stack[0], l0);
	let replayed = d.doc.layer(stack[1]);
	assert_eq!(replayed.origin, Some(l2));
}

// spec: BRN#forking
#[test]
fn forking_stops_at_the_first_layer_that_overlaps_what_was_left_out() {
	let mut d = Doc::with("aaa bbb");
	let l1 = d.named("one");
	d.replace("aaa", "AAA");
	let l2 = d.named("two");
	d.replace("bbb", "BBB");
	let l3 = d.named("three");
	d.replace("AAA", "x");
	let l4 = d.named("four");
	d.replace("BBB", "B");
	d.set(l1, 0);
	d.fork();
	assert_eq!(d.text(), "aaa BBB");
	let view = d.view();
	assert!(view.editable);
	assert!(view.hidden.is_empty());
	let origins: Vec<_> = view.layers.iter().map(|l| l.origin).collect();
	assert_eq!(origins, [None, Some(l2)]);
	let parent = d.doc.active_branch().parent.clone().expect("forked");
	assert_eq!(parent.left_out, [l1, l3, l4]);
}

// spec: BRN#forking
#[test]
fn forking_only_the_top_layer_copies_the_new_active_layer() {
	let (mut d, [l0, l1, l2]) = three_layers();
	d.set(l2, 0);
	d.fork();
	let stack = d.doc.stack().to_vec();
	assert_eq!(stack[0], l0);
	assert_eq!(d.doc.layer(stack[1]).origin, Some(l1));
	d.type_at(0, 0, "zero ");
	assert_eq!(d.doc.layer(l1).history.len(), 1);
}

// spec: BRN#branches
#[test]
fn the_branch_forked_from_is_unchanged() {
	let (mut d, [_, l1, _]) = three_layers();
	d.set(l1, 0);
	let branch = d.doc.active_branch().clone();
	let layers: Vec<_> = branch
		.stack
		.iter()
		.map(|&l| d.doc.layer(l).clone())
		.collect();
	d.fork();
	d.type_at(0, 0, "zero ");
	d.replace("one", "1");
	assert_eq!(d.doc.branches()[0], branch);
	for layer in layers {
		assert_eq!(*d.doc.layer(layer.id), layer);
	}
}

// spec: BRN#branches
#[test]
fn typing_after_a_fork_goes_into_the_new_branch() {
	let (mut d, [_, l1, _]) = three_layers();
	d.set(l1, 0);
	d.fork();
	let active = d.top();
	assert_eq!(d.doc.active_branch().stack.last(), Some(&active));
	d.type_at(0, 0, "zero ");
	assert_eq!(d.text(), "zero one two 3");
	assert_eq!(
		d.areas(active),
		crate::pairs(&[("", "zero "), ("three", "3")])
	);
}

#[test]
fn forking_with_nothing_unapplied_is_refused() {
	let (mut d, _) = three_layers();
	assert_eq!(d.doc.fork_preview(), Err(Refusal::NothingUnapplied));
}

// spec: BRN#forking
#[test]
fn floating_layers_are_kept_when_replay_stops() {
	let mut d = Doc::with("aaa bbb");
	d.layer(ashling_core::Kind::Classification, true);
	let f = d.floating_top();
	d.declare_in(f, "bbb");
	let l1 = d.named("one");
	d.replace("aaa", "AAA");
	d.named("two");
	d.replace("AAA", "x");
	d.set(l1, 0);
	d.fork();
	let view = d.view();
	let top = view.layers.last().expect("layers");
	assert!(top.floating);
	assert_eq!(top.origin, Some(f));
	assert_eq!(d.areas(top.id), crate::pairs(&[("bbb", "bbb")]));
	assert_eq!(d.text(), "aaa bbb");
}
