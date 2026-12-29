use ashling_core::{Classified, Document, Kind, Side};
use proptest::prelude::*;

use crate::START;

#[derive(Clone, Debug)]
enum Action {
	Type {
		at: usize,
		del: usize,
		text: String,
		side: Option<Side>,
		wait: u64,
	},
	Declare {
		at: usize,
		len: usize,
		output: Option<String>,
		floating: bool,
	},
	Paste {
		at: usize,
		del: usize,
		text: String,
		classified: (usize, usize),
		label: String,
	},
	NewLayer {
		kind: Kind,
		floating: bool,
	},
	State {
		layer: usize,
		applied: bool,
		shown: bool,
	},
	Revert {
		layer: usize,
		area: usize,
	},
	Fork,
	Leave,
	Undo,
	Redo,
}

fn action() -> impl Strategy<Value = Action> {
	let side = prop_oneof![
		Just(None),
		Just(Some(Side::Before)),
		Just(Some(Side::After))
	];
	prop_oneof![
		6 => (any::<usize>(), 0..4usize, "[a-c \n]{0,4}", side, prop_oneof![Just(1u64), Just(4_000_000)])
			.prop_map(|(at, del, text, side, wait)| Action::Type { at, del, text, side, wait }),
		2 => (any::<usize>(), 0..6usize, "[a-c \n]{0,6}", (0..6usize, 0..8usize), "[NM]")
			.prop_map(|(at, del, text, classified, label)| Action::Paste { at, del, text, classified, label }),
		2 => (any::<usize>(), 1..5usize, proptest::option::of("[x-z]{0,3}"), any::<bool>())
			.prop_map(|(at, len, output, floating)| Action::Declare { at, len, output, floating }),
		1 => prop_oneof![
			Just(Action::NewLayer { kind: Kind::Transformation, floating: false }),
			Just(Action::NewLayer { kind: Kind::Classification, floating: false }),
			Just(Action::NewLayer { kind: Kind::Classification, floating: true }),
		],
		3 => (any::<usize>(), any::<bool>(), any::<bool>())
			.prop_map(|(layer, applied, shown)| Action::State { layer, applied, shown }),
		2 => (any::<usize>(), 0..4usize).prop_map(|(layer, area)| Action::Revert { layer, area }),
		1 => Just(Action::Fork),
		1 => Just(Action::Leave),
		1 => Just(Action::Undo),
		1 => Just(Action::Redo),
	]
}

fn run(doc: &mut Document, now: &mut u64, action: &Action) -> Vec<ashling_core::Op> {
	let len = doc.view().text.chars().count();
	let stack = doc.stack().to_vec();
	let pick = |i: usize| stack.get(i % stack.len().max(1)).copied();
	*now += 1;
	let result = match action {
		Action::Type {
			at,
			del,
			text,
			side,
			wait,
		} => {
			*now += wait;
			let from = at % (len + 1);
			let to = (from + del).min(len);
			doc.type_change(from, to, text, *now, *side)
		}
		Action::Paste {
			at,
			del,
			text,
			classified: (start, end),
			label,
		} => {
			let from = at % (len + 1);
			let to = (from + del).min(len);
			let classified = Classified {
				layer: None,
				label: label.clone(),
				from: *start,
				to: *end,
			};
			doc.paste(from, to, text, vec![classified], *now, None)
		}
		Action::Declare {
			at,
			len: n,
			output,
			floating,
		} => {
			let from = at % (len + 1);
			let to = (from + n).min(len);
			let layer = if *floating {
				stack
					.iter()
					.rev()
					.copied()
					.find(|&l| doc.view().layers.iter().any(|v| v.id == l && v.floating))
			} else {
				None
			};
			let output = if layer.is_some() {
				None
			} else {
				output.as_deref()
			};
			doc.declare_area(from, to, layer, output, *now)
		}
		Action::NewLayer { kind, floating } => doc.start_layer(*kind, *floating, None, *now),
		Action::State {
			layer,
			applied,
			shown,
		} => match pick(*layer) {
			Some(l) => doc.change_state(l, *applied, *shown),
			None => Ok(vec![]),
		},
		Action::Revert { layer, area } => match pick(*layer) {
			Some(l) => doc.revert_area(l, *area, *now),
			None => Ok(vec![]),
		},
		Action::Fork => doc.fork_preview(),
		Action::Leave => doc.exit_preview(),
		Action::Undo => doc.undo_edit(),
		Action::Redo => doc.redo_edit(),
	};
	result.unwrap_or_default()
}

proptest! {
	#![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

	#[test]
	fn invariants_hold_over_random_sessions(actions in proptest::collection::vec(action(), 1..40)) {
		let mut doc = Document::new();
		let mut now = START;
		let mut log = Vec::new();
		for action in &actions {
			let before = doc.clone();
			let ops = run(&mut doc, &mut now, action);
			if ops.is_empty() {
				prop_assert_eq!(&doc, &before, "a refused action changed nothing");
			}
			log.extend(ops);
			let view = doc.view();

			// spec: STK#computability
			if view.editable {
				prop_assert!(view.hidden.is_empty(), "every branch is wholly computable");
			}

			// spec: LST#changing-states
			for layer in &view.layers {
				let mut toggled = doc.clone();
				toggled.change_state(layer.id, layer.applied, !layer.shown).expect("markings toggle");
				let other = toggled.view();
				prop_assert_eq!(&other.text, &view.text);
				prop_assert_eq!(&other.hidden, &view.hidden);
			}

			// Unapplying a layer and leaving the preview loses and duplicates nothing.
			if view.editable && let Some(layer) = view.layers.iter().find(|l| l.kind == Kind::Transformation) {
				let mut peeked = doc.clone();
				peeked.change_state(layer.id, false, true).expect("unapply");
				peeked.exit_preview().expect("leave");
				prop_assert_eq!(peeked.view().text, view.text.clone());
			}
		}

		// spec: DOC#keeping-the-document
		let saved = doc.save().expect("saves");
		prop_assert_eq!(&Document::restore(&saved).expect("restores"), &doc);
		prop_assert_eq!(Document::replay(&log).expect("log replays"), doc);
	}

	/// A saved document with one digit changed is refused, or opens as something usable.
	// spec: DOC#keeping-the-document
	#[test]
	fn damage_never_crashes(
		actions in proptest::collection::vec(action(), 1..25),
		place in any::<proptest::sample::Index>(),
		digit in 0..10_u8,
	) {
		let mut doc = Document::new();
		let mut now = START;
		for action in &actions {
			run(&mut doc, &mut now, action);
		}
		let mut saved = doc.save().expect("saves").into_bytes();
		let digits: Vec<usize> = (0..saved.len()).filter(|&i| saved[i].is_ascii_digit()).collect();
		saved[digits[place.index(digits.len())]] = b'0' + digit;
		let saved = String::from_utf8(saved).expect("still text");
		if let Ok(mut opened) = Document::restore(&saved) {
			opened.view();
			for action in &actions {
				run(&mut opened, &mut now, action);
				opened.view();
			}
		}
	}

	/// Typing alone, across layers and markings, gives the same text as editing a plain string.
	#[test]
	fn typed_text_matches_a_plain_string(actions in proptest::collection::vec(action(), 1..60)) {
		let mut doc = Document::new();
		let mut now = START;
		let mut model: Vec<char> = Vec::new();
		for action in &actions {
			match action {
				Action::Type { at, del, text, .. } => {
					let len = model.len();
					let from = at % (len + 1);
					let to = (from + del).min(len);
					run(&mut doc, &mut now, action);
					model.splice(from..to, text.chars());
				}
				Action::NewLayer { .. } => {
					run(&mut doc, &mut now, action);
				}
				Action::State { layer, shown, .. } => {
					let stack = doc.stack().to_vec();
					if let Some(&l) = stack.get(layer % stack.len().max(1)) {
						doc.change_state(l, true, *shown).expect("markings");
					}
				}
				_ => {}
			}
			prop_assert_eq!(doc.view().text, model.iter().collect::<String>());
		}
	}
}
