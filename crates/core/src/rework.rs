//! Changing a transcript to what its author would have written.

use std::ops::Range;

use crate::{
	atoms::AtomId,
	dictation::{TRANSCRIPT, changes, extend, finished_layer, in_word},
	document::{Document, Refusal},
	layer::{Content, LayerId},
	op::Op,
};

const REWORKED: &str = "Reworked";

// spec: DIC#reworking-with-a-model
impl Document {
	/// What the text now has where the latest transcript that says this was put in, for it to be
	/// reworked. Refused where the author changed it.
	pub fn reworkable(&self, transcript: &str) -> Result<String, Refusal> {
		if !self.is_editable() {
			return Err(Refusal::NotEditable);
		}
		let area = self.spoken_area(transcript)?;
		let text = self.view().text;
		Ok(text.chars().skip(area.start).take(area.len()).collect())
	}

	/// Changes a transcript from what was [`reworkable`](Self::reworkable) to what was made of it, in
	/// a layer above it. Returns the operations to log.
	pub fn rework(
		&mut self,
		transcript: &str,
		was: &str,
		reworked: &str,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		if self.reworkable(transcript)? != was {
			return Err(Refusal::Changed);
		}
		let start = self.spoken_area(transcript)?.start;
		let changes = joined(was, changes(was, reworked.trim()));
		if changes.is_empty() {
			return Ok(Vec::new());
		}
		let layer = LayerId(self.layers.len() as u32);
		let mut ops = vec![finished_layer(REWORKED, now)];
		for (range, text) in changes.into_iter().rev() {
			let range = start + range.start..start + range.end;
			ops.push(extend(layer, range, text, now));
		}
		self.run(ops)
	}

	/// Where the latest transcript that says this is in the text, with what tidied it.
	fn spoken_area(&self, transcript: &str) -> Result<Range<usize>, Refusal> {
		// Its parts may have been set apart otherwise than they are in the whole.
		let wanted: Vec<char> = transcript.chars().filter(|c| !c.is_whitespace()).collect();
		if wanted.is_empty() {
			return Err(Refusal::Empty);
		}
		let ctx = self.ctx(false);
		let order = ctx.atoms.order();
		let (first, last) = ctx
			.layers
			.iter()
			.rev()
			.find_map(|layer| {
				let Content::Transformation { created, .. } = &layer.content else {
					return None;
				};
				if !layer.finished {
					return None;
				}
				let said: Vec<AtomId> = order
					.iter()
					.copied()
					.filter(|a| created.contains(a) && !ctx.atoms.char(*a).is_whitespace())
					.collect();
				let latest = said.len().checked_sub(wanted.len())?;
				let from = (0..=latest).rev().find(|&from| {
					let here = said[from..].iter().map(|&a| ctx.atoms.char(a));
					wanted.iter().copied().eq(here.take(wanted.len()))
				})?;
				let (first, last) = (said[from], said[from + wanted.len() - 1]);
				Some((ctx.atoms.index(first), ctx.atoms.index(last)))
			})
			.ok_or(Refusal::NoSuchArea)?;

		let by_the_author = |layer: Option<usize>| layer.is_some_and(|l| !ctx.layers[l].finished);
		if order[first..=last]
			.iter()
			.any(|&a| by_the_author(ctx.creator(a)) || by_the_author(ctx.remover(a)))
		{
			return Err(Refusal::Changed);
		}

		// What was put in at either end when it was tidied, such as a quotation mark.
		let shown = ctx.visible_indices();
		let added = |&i: &usize| {
			let atom = order[i];
			!ctx.atoms.char(atom).is_whitespace()
				&& ctx.creator(atom).is_some_and(|l| {
					let layer = ctx.layers[l];
					layer.finished && layer.name.as_deref() != Some(TRANSCRIPT)
				})
		};
		let from = shown.partition_point(|&i| i < first);
		let to = shown.partition_point(|&i| i <= last);
		let before = shown[..from].iter().rev().take_while(|i| added(i)).count();
		let after = shown[to..].iter().take_while(|i| added(i)).count();
		let area = from - before..to + after;
		if area.is_empty() {
			return Err(Refusal::Empty);
		}
		Ok(area)
	}
}

/// Makes one of changes with no word between them, so that they are reverted together.
fn joined(from: &str, changes: Vec<(Range<usize>, String)>) -> Vec<(Range<usize>, String)> {
	let chars: Vec<char> = from.chars().collect();
	let mut joined: Vec<(Range<usize>, String)> = Vec::new();
	for (range, text) in changes {
		if let Some((last, before)) = joined.last_mut() {
			let between = &chars[last.end..range.start];
			if !between.iter().any(|&c| in_word(c)) {
				before.extend(between);
				before.push_str(&text);
				last.end = range.end;
				continue;
			}
		}
		joined.push((range, text));
	}
	joined
}

#[cfg(test)]
mod tests {
	use proptest::prelude::*;

	use super::*;
	use crate::{Aside, AsideKind};

	const SAID: &str = "So, um, the harbour. The harbour is cold. And, uh, the dog.";

	fn dictated() -> Document {
		let mut doc = Document::new();
		doc.type_change(0, 0, "Before. After.", 0, None)
			.expect("typed");
		doc.dictate(8, SAID, None, None, 1).expect("dictated");
		doc
	}

	// spec: DIC#reworking-with-a-model
	#[test]
	fn a_transcript_is_reworked_in_a_layer_above_it() {
		let mut doc = dictated();
		let was = doc.reworkable(SAID).expect("there");
		assert_eq!(was, "So the harbour. The harbour is cold. And the dog.");
		let ops = doc
			.rework(SAID, &was, "The harbour is cold.\nAnd the dog?", 2)
			.expect("reworked");
		let text = "Before. The harbour is cold.\nAnd the dog? After.";
		assert_eq!(doc.view().text, text);
		let mut other = dictated();
		for op in &ops {
			other.apply(op).expect("followed");
		}
		assert_eq!(other, doc);

		let layers = doc.view().layers;
		let reworked = layers.last().expect("a layer");
		assert_eq!(reworked.label, "Reworked");
		assert_eq!(reworked.areas.len(), 3);
		doc.change_state(reworked.id, false, false)
			.expect("unapplied");
		assert_eq!(doc.view().text, format!("Before. {was} After."));
	}

	// spec: DIC#reworking-with-a-model
	#[test]
	fn its_parts_and_what_tidied_them_are_reworked_with_it() {
		let mut doc = Document::new();
		doc.dictate(0, "Who, um, me?", Some("\"Who, me?\""), None, 1)
			.expect("dictated");
		let layer = doc.transcript_layer();
		let end = doc.view().text.chars().count();
		doc.dictate(end, "No, you.", Some("\"No, you.\""), layer, 2)
			.expect("dictated");
		let said = "Who, um, me? No, you.";
		let was = doc.reworkable(said).expect("there");
		assert_eq!(was, "\"Who, me?\" \"No, you.\"");
		doc.rework(said, &was, "\"Who?\"\n\"You.\"", 3)
			.expect("reworked");
		assert_eq!(doc.view().text, "\"Who?\"\n\"You.\"");
	}

	// spec: DIC#reworking-with-a-model
	#[test]
	fn what_the_author_changed_isnt_reworked() {
		let mut doc = dictated();
		let was = doc.reworkable(SAID).expect("there");
		doc.type_change(0, 6, "Then", 2, None).expect("typed");
		assert_eq!(doc.reworkable(SAID).as_ref(), Ok(&was));
		doc.type_change(10, 10, "x", 3, None).expect("typed");
		assert_eq!(doc.reworkable(SAID), Err(Refusal::Changed));
		assert_eq!(doc.rework(SAID, &was, "No.", 4), Err(Refusal::Changed));
		assert_eq!(doc.reworkable("Something."), Err(Refusal::NoSuchArea));

		let mut doc = dictated();
		assert_eq!(doc.rework(SAID, "Else.", "No.", 2), Err(Refusal::Changed));
		assert_eq!(doc.rework(SAID, &was, &was, 2), Ok(Vec::new()));
	}

	// spec: LYR#merging-within-a-layer
	#[test]
	fn what_replaces_two_asides_is_neither() {
		let said = "One. Two.";
		let mut doc = Document::new();
		doc.dictate(0, said, None, None, 1).expect("dictated");
		let note = |from, to| Aside {
			from,
			to,
			kind: AsideKind::Note,
		};
		doc.mark_asides(said, &[note(0, 3), note(5, 9)], 1)
			.expect("marked");
		doc.rework(said, said, "Else", 2).expect("reworked");
		assert_eq!(doc.view().text, "Else");
		let layers = doc.view().layers;
		let notes = layers.iter().find(|l| l.label == "Notes");
		assert!(notes.expect("a layer").areas.is_empty());
	}

	proptest! {
		// spec: DIC#reworking-with-a-model
		#[test]
		fn only_the_transcript_is_reworked(
			said in "[A-Za-zé.,? ]{1,24}(um, )?[a-z. ]{0,12}",
			reworked in "[A-Za-zé.,?\n ]{0,40}",
		) {
			prop_assume!(!said.trim().is_empty());
			let mut doc = Document::new();
			doc.type_change(0, 0, "(Before.) (After.)", 0, None).expect("typed");
			doc.dictate(10, &said, None, None, 1).expect("dictated");
			let Ok(was) = doc.reworkable(&said) else {
				return Ok(());
			};
			let before = doc.view().text;
			doc.rework(&said, &was, &reworked, 2).expect("reworked");
			let (untouched, rest) = before.split_at("(Before.) ".len());
			let after = rest.replacen(&was, reworked.trim(), 1);
			prop_assert_eq!(doc.view().text, format!("{untouched}{after}"));
		}
	}
}
