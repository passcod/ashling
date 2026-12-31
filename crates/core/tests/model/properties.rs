use std::collections::BTreeSet;

use ashling_core::{Classified, Clipping, Document, Kind, NamedStyle, Setting, Side, Styled};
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
	Unclassify {
		at: usize,
		len: usize,
		layer: usize,
	},
	PastePlain {
		at: usize,
		del: usize,
		text: String,
	},
	Paste {
		at: usize,
		del: usize,
		text: String,
		classified: (usize, usize),
		label: String,
		styled: Option<(bool, String, String)>,
	},
	Format {
		at: usize,
		len: usize,
		paragraph: bool,
		property: String,
		value: String,
	},
	TypeStyled {
		at: usize,
		text: String,
		value: String,
	},
	Name {
		style: Option<usize>,
		name: String,
		value: String,
	},
	Unname(usize),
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
		2 => (any::<usize>(), 0..6usize, "[a-c \n]{0,6}", (0..6usize, 0..8usize), "[NM]", proptest::option::of((any::<bool>(), "p|style", "[vw1]?")))
			.prop_map(|(at, del, text, classified, label, styled)| Action::Paste { at, del, text, classified, label, styled }),
		3 => (any::<usize>(), 0..6usize, any::<bool>(), "p|q|style", "[vw01]?")
			.prop_map(|(at, len, paragraph, property, value)| Action::Format { at, len, paragraph, property, value }),
		1 => (proptest::option::of(0..3usize), "[uvw ]", "[vw]|none")
			.prop_map(|(style, name, value)| Action::Name { style, name, value }),
		1 => (0..3usize).prop_map(Action::Unname),
		1 => (any::<usize>(), "[a-c\n]{1,3}", "[vw]?")
			.prop_map(|(at, text, value)| Action::TypeStyled { at, text, value }),
		2 => (any::<usize>(), 1..5usize, proptest::option::of("[x-z]{0,3}"), any::<bool>())
			.prop_map(|(at, len, output, floating)| Action::Declare { at, len, output, floating }),
		2 => (any::<usize>(), 0..5usize, any::<usize>())
			.prop_map(|(at, len, layer)| Action::Unclassify { at, len, layer }),
		1 => (any::<usize>(), 0..6usize, "[a-c\n]{1,3}")
			.prop_map(|(at, del, text)| Action::PastePlain { at, del, text }),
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
			styled,
		} => {
			let from = at % (len + 1);
			let to = (from + del).min(len);
			let classified = Classified {
				layer: None,
				label: label.clone(),
				from: *start,
				to: *end,
			};
			let styled = styled.iter().map(|(paragraph, property, value)| Styled {
				from: *start,
				to: if *paragraph { *start } else { *end },
				paragraph: *paragraph,
				property: property.clone(),
				value: value.clone(),
			});
			let clipping = Clipping {
				text: text.clone(),
				classified: vec![classified],
				styled: styled.collect(),
				styles: vec![NamedStyle {
					style: 1,
					name: "w".into(),
					look: vec![Setting::from(("p", "v"))],
				}],
			};
			doc.paste(from, to, clipping, *now, None)
		}
		Action::Format {
			at,
			len: n,
			paragraph,
			property,
			value,
		} => {
			let from = at % (len + 1);
			let styled = Styled {
				from,
				to: (from + n).min(len),
				paragraph: *paragraph,
				property: property.clone(),
				value: value.clone(),
			};
			doc.format(vec![styled], *now)
		}
		Action::TypeStyled { at, text, value } => {
			let from = at % (len + 1);
			let styled = Styled {
				from,
				to: from + text.chars().count(),
				paragraph: false,
				property: "p".into(),
				value: value.clone(),
			};
			doc.type_styled(from, from, text, vec![styled], *now, None)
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
		Action::Unclassify { at, len: n, layer } => match pick(*layer) {
			Some(l) => {
				let from = at % (len + 1);
				doc.unclassify_area(from, (from + n).min(len), l, *now)
			}
			None => Ok(vec![]),
		},
		Action::PastePlain { at, del, text } => {
			let from = at % (len + 1);
			doc.paste_plain(from, (from + del).min(len), text, vec![], *now, None)
		}
		Action::Name { style, name, value } => {
			doc.name_style(*style, name, vec![Setting::from(("p", value))])
		}
		Action::Unname(style) => doc.remove_style(*style),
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
			let ops_made = ops.clone();
			log.extend(ops);
			let view = doc.view();

			// spec: FMT#formatting-and-layers
			if let Action::Format { .. } = action {
				prop_assert_eq!(&view.text, &before.view().text);
			}
			if let Action::Unclassify { .. } = action {
				prop_assert_eq!(&view.text, &before.view().text);
				if !ops_made.is_empty() && before.view().editable {
					let mut undone = doc.clone();
					undone.undo_edit().expect("undone");
					let areas = |doc: &Document| {
						let layers = doc.view().layers.into_iter();
						layers.filter(|l| l.kind == Kind::Classification).map(|l| (l.id, l.areas)).collect::<Vec<_>>()
					};
					prop_assert_eq!(areas(&undone), areas(&before));
				}
			}
			let shown: Vec<char> = view.text.chars().collect();
			// spec: FMT#named-styles
			prop_assert!(view.dressed.windows(2).all(|w| w[0].to <= w[1].from));
			prop_assert!(view.dressed.iter().all(|d| d.from < d.to && d.to <= shown.len()));
			let names: BTreeSet<&str> = view.styles.iter().map(|s| &*s.name).collect();
			prop_assert_eq!(names.len(), view.styles.len());
			if view.editable {
				let written = doc.written(&[]).expect("all there");
				prop_assert_eq!(&written.dressed, &view.dressed);
				let mut paragraphs: Vec<_> = view.styled.iter().filter(|s| s.paragraph).collect();
				paragraphs.sort_by_key(|s| s.from);
				prop_assert!(paragraphs.into_iter().eq(&written.paragraphs));
			}
			for s in &view.styled {
				prop_assert!(!s.value.is_empty() && s.to <= shown.len());
				prop_assert_eq!(s.paragraph, s.from == s.to);
				prop_assert!(!s.paragraph || s.from == 0 || shown[s.from - 1] == '\n');
			}

			// spec: LYR#merging-within-a-layer
			for layer in &view.layers {
				let mut marks: Vec<_> = view.marks.iter().filter(|m| m.layer == layer.id && m.from < m.to).collect();
				marks.sort_by_key(|m| m.from);
				prop_assert!(marks.windows(2).all(|m| m[0].to <= m[1].from), "areas overlap: {:?}", marks);
			}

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
				let peeked = peeked.view();
				prop_assert_eq!(peeked.text, view.text.clone());
				prop_assert_eq!(peeked.styled, view.styled.clone());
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
				Action::NewLayer { .. } | Action::Format { .. } => {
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
