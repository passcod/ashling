use ashling_core::{Kind, Refusal, Side};

use crate::Doc;

// spec: DOC#keeping-the-document
#[test]
fn a_replayed_log_rebuilds_the_document_exactly() {
	let mut d = Doc::with("Mary had a little lamb. A note.");
	d.layer(Kind::Classification, true);
	let f = d.floating_top();
	d.declare_in(f, "A note.");
	let l1 = d.named("one");
	d.replace("little", "small");
	d.replace("note", "remark");
	d.undo();
	d.type_side(23, 23, "!", Some(Side::After));
	let c = d.layer(Kind::Classification, false);
	d.declare("Mary", None);
	d.type_at(0, 0, "So ");
	d.revert(l1, 0);
	d.set(l1, 0);
	d.fork();
	let copy = d
		.view()
		.layers
		.iter()
		.find(|l| l.origin == Some(c))
		.expect("replayed")
		.id;
	d.shown(copy, false);
	assert_eq!(d.replayed(), d.doc);
}

// spec: DOC#export
#[test]
fn export_uses_the_effects_and_ignores_the_markings() {
	let mut d = Doc::with("one two three");
	let l1 = d.named("one");
	d.replace("two", "2");
	d.set(l1, 3);
	assert_eq!(d.doc.export(), Ok("one 2 three".into()));
	d.set(l1, 2);
	assert_eq!(d.doc.export(), Ok("one 2 three".into()));
	d.set(l1, 1);
	assert_eq!(d.doc.export(), Ok("one two three".into()));
	d.set(l1, 0);
	assert_eq!(d.doc.export(), Ok("one two three".into()));
}

// spec: DOC#export
#[test]
fn export_is_refused_while_partly_computable() {
	let mut d = Doc::with("one two three");
	let l1 = d.named("one");
	d.replace("two", "2");
	d.named("two");
	d.replace("2", "deux");
	d.set(l1, 0);
	assert_eq!(d.doc.export(), Err(Refusal::PartlyComputable));
}
