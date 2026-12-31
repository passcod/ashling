//! Taking classifications along with the text they cover.

use serde::{Deserialize, Serialize};

use crate::{
	document::{Document, Refusal},
	edit::Side,
	format::{NamedStyle, Styled},
	layer::{Kind, LayerId},
	op::Op,
	prose::PARAGRAPH,
};

/// Part of a text that a floating classification layer covers. Offsets count characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct Classified {
	/// Which layer that is, where it's known to be of the same document.
	pub layer: Option<LayerId>,
	pub label: String,
	pub from: usize,
	pub to: usize,
}

/// Text copied from a document, with what goes with it. Offsets are in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clipping {
	pub text: String,
	pub classified: Vec<Classified>,
	pub styled: Vec<Styled>,
	/// The named styles it's formatted with.
	pub styles: Vec<NamedStyle>,
}

impl Document {
	/// What the floating layers cover of a range of the text, with offsets in that range.
	// spec: EDT#copying-and-pasting
	pub fn classified(&self, from: usize, to: usize) -> Vec<Classified> {
		let view = self.projected(true);
		let mut found = Vec::new();
		for layer in view.layers.iter().filter(|l| l.floating) {
			for mark in view.marks.iter().filter(|m| m.layer == layer.id) {
				let (start, end) = (mark.from.max(from), mark.to.min(to));
				if start < end {
					found.push(Classified {
						layer: Some(layer.id),
						label: layer.label.clone(),
						from: start - from,
						to: end - from,
					});
				}
			}
		}
		found
	}

	/// Whether a floating area covers some of a range and not the rest.
	pub(crate) fn is_classified_in_part(&self, from: usize, to: usize) -> bool {
		let mut classified = self.classified(from, to).into_iter();
		classified.any(|c| c.from > 0 || c.to < to - from)
	}

	/// Puts text in place of the range `from..to` as if typed, classified and formatted as it was
	/// where it was copied from. Returns the operations to log.
	// spec: EDT#copying-and-pasting
	pub fn paste(
		&mut self,
		from: usize,
		to: usize,
		clipping: Clipping,
		now: u64,
		side: Option<Side>,
	) -> Result<Vec<Op>, Refusal> {
		let Clipping {
			text,
			classified,
			styled,
			styles,
		} = clipping;
		let length = text.chars().count();
		let place = |at: usize| from + at.min(length);
		let areas = classified
			.into_iter()
			.map(|c| Classified {
				from: place(c.from),
				to: place(c.to),
				..c
			})
			.collect();

		// spec: FMT#text-put-in
		let shown: Vec<char> = self.view().text.chars().collect();
		let starts = from == 0 || shown.get(from - 1) == Some(&PARAGRAPH);
		let alone = shown.get(to).is_none_or(|&c| c == PARAGRAPH) || text.contains(PARAGRAPH);
		let styled: Vec<Styled> = styled
			.into_iter()
			.filter(|s| !s.paragraph || s.from > 0 || (starts && alone))
			.map(|s| Styled {
				from: place(s.from),
				to: place(s.to),
				..s
			})
			.collect();
		let dressed = styled.iter().any(|s| !s.paragraph);
		let put = Op::Paste {
			from,
			to,
			text,
			at: now,
			side,
			dressed,
		};
		self.together(|doc| {
			let (styled, mut ops) = doc.settle_styles(styled, styles)?;
			ops.extend(doc.run(doc.transformation_layer_first(now, true, put))?);
			ops.extend(doc.dress(styled, now)?);
			ops.extend(doc.classify(areas, now)?);
			Ok(ops)
		})
	}

	/// Classifies parts of the text in the layers named, starting those there aren't.
	pub(crate) fn classify(
		&mut self,
		areas: Vec<Classified>,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		let mut ops = Vec::new();
		let mut started: Vec<(String, LayerId)> = Vec::new();
		for Classified {
			layer,
			label,
			from,
			to,
		} in areas
		{
			if from >= to {
				continue;
			}
			let floating = |l: LayerId| self.layer(l).content.is_floating();
			let stack = self.stack();
			let layer = layer
				.filter(|&l| stack.contains(&l) && floating(l))
				.or_else(|| {
					let mut stack = stack.iter().copied();
					stack.find(|&l| floating(l) && self.layer(l).label() == label)
				})
				.or_else(|| started.iter().find(|(s, _)| *s == label).map(|(_, l)| *l))
				.unwrap_or_else(|| {
					ops.push(Op::NewLayer {
						kind: Kind::Classification,
						floating: true,
						name: Some(label.clone()),
						at: now,
						finished: false,
					});
					let layer = LayerId((self.layers.len() + started.len()) as u32);
					started.push((label, layer));
					layer
				});
			ops.push(Op::Declare {
				from,
				to,
				layer: Some(layer),
				output: None,
				at: now,
			});
		}
		if ops.is_empty() {
			return Ok(ops);
		}
		self.run(ops)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn written(text: &str) -> Document {
		let mut doc = Document::new();
		doc.type_change(0, 0, text, 0, None).expect("typed");
		doc
	}

	/// Starts a floating layer that covers a range.
	fn cover(doc: &mut Document, name: Option<&str>, from: usize, to: usize) -> LayerId {
		doc.start_layer(Kind::Classification, true, name.map(str::to_owned), 0)
			.expect("started");
		let layer = doc.view().layers.last().expect("a layer").id;
		doc.declare_area(from, to, Some(layer), None, 0)
			.expect("declared");
		layer
	}

	fn areas(doc: &Document) -> Vec<(String, Vec<String>)> {
		let layers = doc.view().layers.into_iter().filter(|l| l.floating);
		layers
			.map(|l| (l.label, l.areas.into_iter().map(|a| a.input).collect()))
			.collect()
	}

	fn elsewhere(classified: Vec<Classified>) -> Vec<Classified> {
		let apart = |c| Classified { layer: None, ..c };
		classified.into_iter().map(apart).collect()
	}

	fn is(areas: &[(String, Vec<String>)], wanted: &[(&str, &[&str])]) {
		let areas: Vec<(&str, Vec<&str>)> = areas
			.iter()
			.map(|(l, a)| (&**l, a.iter().map(|a| &**a).collect()))
			.collect();
		let wanted: Vec<_> = wanted.iter().map(|(l, a)| (*l, a.to_vec())).collect();
		assert_eq!(areas, wanted);
	}

	fn clipping(text: &str, classified: Vec<Classified>) -> Clipping {
		Clipping {
			text: text.into(),
			classified,
			..Clipping::default()
		}
	}

	// spec: EDT#copying-and-pasting
	#[test]
	fn classifications_go_with_the_text_to_another_document() {
		let mut from = written("One. Two é𝄞. Three.");
		let notes = cover(&mut from, Some("Notes"), 5, 12);
		cover(&mut from, None, 9, 12);
		from.change_state(notes, true, false).expect("hidden");
		let copied = elsewhere(from.classified(7, 19));
		let at = |c: &Classified| (c.from, c.to);
		assert_eq!(copied.iter().map(at).collect::<Vec<_>>(), [(0, 5), (2, 5)]);
		assert_eq!(from.classified(0, 5), []);

		let mut to = written("Start end.");
		let ops = to
			.paste(6, 6, clipping("o é𝄞. Three.", copied.clone()), 1, None)
			.expect("pasted");
		assert_eq!(to.view().text, "Start o é𝄞. Three.end.");
		is(
			&areas(&to),
			&[("Notes", &["o é𝄞."]), ("1970-01-01 00:00 UTC", &["é𝄞."])],
		);

		// The layers are there now.
		to.paste(0, 0, clipping("o é𝄞. Three.", copied), 2, None)
			.expect("pasted");
		is(
			&areas(&to),
			&[
				("Notes", &["o é𝄞.", "o é𝄞."]),
				("1970-01-01 00:00 UTC", &["é𝄞.", "é𝄞."]),
			],
		);

		let mut replayed = written("Start end.");
		for op in &ops {
			replayed.apply(op).expect("applied");
		}
		to.undo_edit().expect("undone");
		assert_eq!(replayed.view().text, "Start o é𝄞. Three.end.");
	}

	// spec: EDT#copying-and-pasting
	#[test]
	fn in_the_same_document_the_same_layer_classifies_it() {
		let mut doc = written("One. Two.");
		cover(&mut doc, Some("Notes"), 0, 4);
		cover(&mut doc, Some("Notes"), 5, 9);
		let copied = doc.classified(5, 9);
		doc.type_change(5, 9, "", 1, None).expect("cut");
		doc.paste(0, 0, clipping("Two. ", copied), 1, Some(Side::Before))
			.expect("pasted");
		is(&areas(&doc), &[("Notes", &["One."]), ("Notes", &["Two."])]);

		let undone = doc.view().text;
		doc.undo_edit().expect("undone");
		is(&areas(&doc), &[("Notes", &["One."]), ("Notes", &[])]);
		doc.redo_edit().expect("redone");
		assert_eq!(doc.view().text, undone);
		is(&areas(&doc), &[("Notes", &["One."]), ("Notes", &["Two."])]);
	}

	// spec: EDT#copying-and-pasting
	#[test]
	fn what_is_replaced_does_not_classify_what_replaces_it() {
		let text = "One. Two. Three.";
		for (from, to, notes) in [
			// Around the whole note, then its start, its end, exactly it, and inside it.
			(0, 16, vec!["b"]),
			(3, 7, vec!["b", "o."]),
			(7, 12, vec!["Tw", "b"]),
			(5, 9, vec!["b"]),
			(6, 8, vec!["Ta b c."]),
		] {
			let mut doc = written(text);
			cover(&mut doc, Some("Notes"), 5, 9);
			let copied = Classified {
				layer: None,
				label: "Notes".into(),
				from: 2,
				to: 3,
			};
			doc.paste(from, to, clipping("a b c", vec![copied]), 1, None)
				.expect("pasted");
			let left: String = text.chars().take(from).collect();
			let right: String = text.chars().skip(to).collect();
			assert_eq!(doc.view().text, format!("{left}a b c{right}"));
			is(&areas(&doc), &[("Notes", &notes)]);

			let saved = Document::restore(&doc.save().expect("saved")).expect("restored");
			assert_eq!(saved.view(), doc.view());
			doc.undo_edit().expect("undone");
			assert_eq!(doc.view().text, text);
			is(&areas(&doc), &[("Notes", &["Two."])]);
		}
	}

	// spec: EDT#undo-and-redo
	#[test]
	fn undoing_brings_back_a_classification_whatever_was_classified_since() {
		let mut doc = written("One. Two. Three.");
		let notes = cover(&mut doc, Some("Notes"), 5, 9);
		doc.type_change(4, 9, "", 1, None).expect("removed");
		doc.declare_area(0, 3, Some(notes), None, 1)
			.expect("declared");
		doc.undo_edit().expect("undone");
		is(&areas(&doc), &[("Notes", &["One", "Two."])]);
		doc.redo_edit().expect("redone");
		is(&areas(&doc), &[("Notes", &["One"])]);

		// Part of what was classified over it is all it is.
		doc.declare_area(0, 11, Some(notes), None, 1)
			.expect("declared");
		doc.undo_edit().expect("undone");
		is(&areas(&doc), &[("Notes", &["One. Two. Three."])]);
	}

	// spec: EDT#undo-and-redo
	#[test]
	fn a_classification_brought_back_joins_what_overlaps_it() {
		for (from, to, joined) in [(8, 14, "Two. Thre"), (0, 7, "One. Two."), (6, 8, "Two.")] {
			let mut doc = written("One. Two. Three.");
			let notes = cover(&mut doc, Some("Notes"), 5, 9);
			doc.unclassify_area(5, 5, notes, 1).expect("unclassified");
			doc.declare_area(from, to, Some(notes), None, 1)
				.expect("declared");
			doc.undo_edit().expect("undone");
			is(&areas(&doc), &[("Notes", &[joined])]);
		}
	}

	// spec: EDT#copying-and-pasting
	#[test]
	fn plain_text_pasted_over_classified_text_is_not_classified() {
		for (from, to) in [(0, 16), (5, 9), (3, 9), (5, 12)] {
			let mut doc = written("One. Two. Three.");
			cover(&mut doc, Some("Notes"), 5, 9);
			doc.paste_plain(from, to, "New", vec![], 1, None)
				.expect("pasted");
			assert!(!doc.view().text.contains("Two"));
			is(&areas(&doc), &[("Notes", &[])]);
			doc.undo_edit().expect("undone");
			is(&areas(&doc), &[("Notes", &["Two."])]);
		}
		let mut doc = written("One. Two. Three.");
		cover(&mut doc, Some("Notes"), 5, 9);
		doc.paste_plain(6, 7, "New", vec![], 1, None)
			.expect("pasted");
		is(&areas(&doc), &[("Notes", &["TNewo."])]);
	}

	// spec: EDT#typing
	#[test]
	fn typing_over_text_classified_in_part_does_not_spread_it() {
		for (from, to, notes) in [
			(0, 16, &[] as &[&str]),
			(3, 7, &["o."]),
			(7, 12, &["Tw"]),
			(5, 9, &["New"]),
			(6, 7, &["TNewo."]),
		] {
			let mut doc = written("One. Two. Three.");
			cover(&mut doc, Some("Notes"), 5, 9);
			let ops = doc.type_change(from, to, "New", 1, None).expect("typed");
			assert_eq!(ops.len(), 1);
			is(&areas(&doc), &[("Notes", notes)]);
			doc.undo_edit().expect("undone");
			is(&areas(&doc), &[("Notes", &["Two."])]);
		}

		// Part of a note is also something else, and all of it is typed over.
		let mut doc = written("One. Two. Three.");
		cover(&mut doc, Some("Notes"), 5, 9);
		cover(&mut doc, Some("Fillers"), 6, 7);
		doc.type_change(5, 9, "New", 1, None).expect("typed");
		is(&areas(&doc), &[("Notes", &["New"]), ("Fillers", &[])]);
	}

	// spec: EDT#unclassifying
	#[test]
	fn classified_text_can_be_unclassified() {
		for (from, to, notes) in [
			(5, 9, &[] as &[&str]),
			(0, 16, &[]),
			(6, 7, &["T", "o."]),
			(0, 7, &["o."]),
			(8, 12, &["Two"]),
			(5, 5, &[]),
			(7, 7, &[]),
			(9, 9, &[]),
		] {
			let mut doc = written("One. Two. Three.");
			let layer = cover(&mut doc, Some("Notes"), 5, 9);
			doc.unclassify_area(from, to, layer, 1)
				.expect("unclassified");
			assert_eq!(doc.view().text, "One. Two. Three.");
			is(&areas(&doc), &[("Notes", notes)]);
			doc.undo_edit().expect("undone");
			is(&areas(&doc), &[("Notes", &["Two."])]);
			doc.redo_edit().expect("redone");
			is(&areas(&doc), &[("Notes", notes)]);
			let saved = Document::restore(&doc.save().expect("saved")).expect("restored");
			assert_eq!(saved.view(), doc.view());
		}

		let mut doc = written("One. Two. Three.");
		let layer = cover(&mut doc, Some("Notes"), 5, 9);
		for (from, to) in [(0, 5), (3, 3), (9, 12)] {
			let refused = doc.unclassify_area(from, to, layer, 1);
			assert_eq!(refused, Err(Refusal::Empty));
		}
	}

	// spec: STK#floating-classification-layers
	#[test]
	fn an_area_whose_text_is_gone_takes_in_nothing() {
		// The notes are on text that a later layer put in, which is then reverted.
		let mut doc = written("One. Three.");
		doc.start_layer(Kind::Transformation, false, None, 1)
			.expect("started");
		let layer = doc.active_layer().expect("active");
		doc.type_change(5, 5, "Two. Four. ", 1, None)
			.expect("typed");
		let notes = cover(&mut doc, Some("Notes"), 5, 9);
		doc.declare_area(10, 15, Some(notes), None, 1)
			.expect("declared");
		doc.start_layer(Kind::Transformation, false, None, 2)
			.expect("started");
		doc.revert_area(layer, 0, 2).expect("reverted");
		assert_eq!(doc.view().text, "One. Three.");
		is(&areas(&doc), &[("Notes", &[])]);

		let reverted = doc.clone();
		for (from, to) in [(5, 5), (0, 11), (4, 6)] {
			doc = reverted.clone();
			doc.type_change(from, to, "New", 3, None).expect("typed");
			is(&areas(&doc), &[("Notes", &[])]);
			doc.undo_edit().expect("undone");
			doc.undo_edit().expect("undone");
			assert_eq!(doc.view().text, "One. Two. Four. Three.");
			is(&areas(&doc), &[("Notes", &["Two.", "Four."])]);
		}
	}

	// spec: LYR#merging-within-a-layer
	#[test]
	fn new_text_goes_in_one_area_of_a_layer_at_most() {
		// The cursor is on the inner side of the first note, but the second is typed over.
		let mut doc = written("One. Two. Three.");
		let notes = cover(&mut doc, Some("Notes"), 0, 4);
		doc.declare_area(5, 9, Some(notes), None, 1)
			.expect("declared");
		doc.type_change(4, 5, "", 1, None).expect("removed");
		doc.type_change(4, 8, "New", 1, Some(Side::Before))
			.expect("typed");
		is(&areas(&doc), &[("Notes", &["One.", "New"])]);

		let mut doc = written("One. Two. Three.");
		let notes = cover(&mut doc, Some("Notes"), 0, 4);
		doc.declare_area(5, 9, Some(notes), None, 1)
			.expect("declared");
		doc.declare_area(0, 9, None, Some("New"), 1)
			.expect("declared");
		is(&areas(&doc), &[("Notes", &[])]);
	}

	// spec: EDT#unclassifying
	#[test]
	fn a_fixed_layer_can_be_unclassified_while_it_is_active() {
		let marked = |doc: &Document| -> Vec<String> {
			let layers = doc.view().layers.into_iter();
			let notes = layers.filter(|l| l.label == "Notes");
			notes.flat_map(|l| l.areas).map(|a| a.input).collect()
		};
		let mut doc = written("One. Two. Three.");
		doc.start_layer(Kind::Classification, false, Some("Notes".into()), 1)
			.expect("started");
		let layer = doc.active_layer().expect("active");
		doc.declare_area(5, 9, None, None, 1).expect("declared");
		doc.unclassify_area(6, 7, layer, 1).expect("unclassified");
		assert_eq!(marked(&doc), &["T", "o."]);
		doc.undo_edit().expect("undone");
		assert_eq!(marked(&doc), &["Two."]);
		doc.redo_edit().expect("redone");
		doc.type_change(0, 0, "x", 1, None).expect("typed");
		let refused = doc.unclassify_area(6, 7, layer, 1);
		assert_eq!(refused, Err(Refusal::NotActive));
	}
}
