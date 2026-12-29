//! Putting transcripts of speech in the text.

use std::ops::Range;

use crate::{
	document::{Document, Refusal},
	layer::Kind,
	op::Op,
};

impl Document {
	/// Puts a transcript in the text at `at`, tidied in a layer above it. Returns the operations
	/// to log.
	// spec: DIC#putting-a-transcript-in-the-document
	pub fn dictate(&mut self, at: usize, transcript: &str, now: u64) -> Result<Vec<Op>, Refusal> {
		if !self.is_editable() {
			return Err(Refusal::NotEditable);
		}
		let transcript = transcript.trim();
		if transcript.is_empty() {
			return Err(Refusal::Empty);
		}
		let around = self.view().text;
		let mut after = around.chars().skip(at);
		let before = at.checked_sub(1).and_then(|i| around.chars().nth(i));
		let mut spoken = String::with_capacity(transcript.len() + 2);
		if before.is_some_and(|c| !c.is_whitespace() && !opens(c)) {
			spoken.push(' ');
		}
		let start = at + spoken.len();
		spoken.push_str(transcript);
		if after
			.next()
			.is_some_and(|c| c.is_alphanumeric() || opens(c))
		{
			spoken.push(' ');
		}

		let mut ops = vec![
			finished_layer("Transcript", now),
			change(at..at, spoken, now),
		];
		let fillers = without_fillers(transcript);
		if !fillers.is_empty() {
			ops.push(finished_layer("Fillers", now));
			for (range, text) in fillers.into_iter().rev() {
				ops.push(change(start + range.start..start + range.end, text, now));
			}
		}
		self.run(ops)
	}
}

fn opens(c: char) -> bool {
	matches!(c, '“' | '‘' | '(' | '[' | '—')
}

fn finished_layer(name: &str, at: u64) -> Op {
	Op::NewLayer {
		kind: Kind::Transformation,
		floating: false,
		name: Some(name.to_owned()),
		at,
		finished: true,
	}
}

fn change(range: Range<usize>, text: String, at: u64) -> Op {
	Op::Change {
		from: range.start,
		to: range.end,
		text,
		at,
		side: None,
	}
}

fn is_filler(word: &[char]) -> bool {
	let mut word: Vec<char> = word.iter().flat_map(|c| c.to_lowercase()).collect();
	// One cut short is written with a hyphen.
	word.truncate(word.len() - usize::from(word.last() == Some(&'-')));
	word.dedup();
	matches!(
		word.iter().collect::<String>().as_str(),
		"um" | "uh" | "uhm" | "erm"
	)
}

fn in_word(c: char) -> bool {
	c.is_alphanumeric() || matches!(c, '-' | '\'' | '’')
}

fn ends_sentence(c: char) -> bool {
	matches!(c, '.' | '?' | '!' | '…')
}

/// The changes that leave out hesitations, in order and apart, by character.
// spec: DIC#fillers
fn without_fillers(text: &str) -> Vec<(Range<usize>, String)> {
	let chars: Vec<char> = text.chars().collect();
	let past = |mut i: usize, wanted: &dyn Fn(char) -> bool| {
		while chars.get(i).is_some_and(|&c| wanted(c)) {
			i += 1;
		}
		i
	};
	let space = |c: char| c.is_whitespace();

	let mut changes: Vec<(Range<usize>, String)> = Vec::new();
	let mut i = 0;
	// Whether what is left out began a sentence that hasn't got to a word that stays.
	let mut beginning = false;
	while i < chars.len() {
		if !in_word(chars[i]) {
			i += 1;
			continue;
		}
		let first = i;
		i = past(i, &in_word);
		if !is_filler(&chars[first..i]) {
			beginning = false;
			continue;
		}
		// Several in a row are left out as one.
		loop {
			let next = past(i, &|c| c == ',' || space(c));
			let end = past(next, &in_word);
			if !is_filler(&chars[next..end]) {
				break;
			}
			i = end;
		}

		let capital = beginning || chars[first].is_uppercase();
		let begins = capital || first == 0;
		let spaced = chars[..first].iter().rev().take_while(|&&c| space(c));
		let before = first - spaced.count();
		let after_comma = before > 0 && chars[before - 1] == ',';
		let (from, to) = match chars.get(i) {
			Some(',') if after_comma && !begins => (before - 1, i + 1),
			Some(',') => (first, past(i + 1, &space)),
			Some(&c) if space(c) => (first, past(i, &space)),
			Some(&c) if ends_sentence(c) && begins => {
				(first, past(past(i, &ends_sentence), &space))
			}
			_ if begins => (first, i),
			_ => (before - usize::from(after_comma), i),
		};
		let from = changes.last().map_or(from, |(last, _)| from.max(last.end));
		i = i.max(to);

		let word = to..past(to, &in_word);
		beginning = capital && (word.is_empty() || is_filler(&chars[word.clone()]));
		if capital && !beginning && chars[to].is_lowercase() {
			i = word.end;
			changes.push((from..to + 1, chars[to].to_uppercase().collect()));
		} else if from > 0 && in_word(chars[from - 1]) && !word.is_empty() {
			changes.push((from..to, " ".to_owned()));
		} else {
			changes.push((from..to, String::new()));
		}
	}
	changes
}

#[cfg(test)]
mod tests {
	use proptest::prelude::*;

	use super::*;

	fn dictated(transcript: &str) -> Document {
		let mut doc = Document::new();
		doc.dictate(0, transcript, 1).expect("dictated");
		doc
	}

	fn tidied(transcript: &str) -> String {
		let doc = dictated(transcript);
		doc.export().expect("computable")
	}

	// spec: DIC#fillers
	#[test]
	fn fillers_go_with_what_set_them_apart() {
		for (spoken, written) in [
			("Um, so it began.", "So it began."),
			("And she, uh- She left.", "And she, She left."),
			("Um, Uh, so it began.", "So it began."),
			("It was, uh, cold.", "It was cold."),
			("It was, um, uh, cold.", "It was cold."),
			("Across the um bridge.", "Across the bridge."),
			("Cold, um and dark.", "Cold, and dark."),
			("It was cold, uh. He left.", "It was cold. He left."),
			("He would, um...", "He would..."),
			("He left. Um. She stayed.", "He left. She stayed."),
			("He left. Umm, she stayed.", "He left. She stayed."),
			("\"Uh, no,\" he said.", "\"No,\" he said."),
			("Different... ... um, schools", "Different... ... schools"),
			("Uhhh, Meng said.", "Meng said."),
			("uh, no", "no"),
			("Um. uh, no", "No"),
			("It was, uh,cold.", "It was cold."),
			("Um", ""),
		] {
			assert_eq!(tidied(spoken), written, "{spoken}");
		}
	}

	// spec: DIC#fillers
	#[test]
	fn what_only_looks_like_a_filler_stays() {
		for spoken in [
			"\"Uh-huh,\" she said, and hummed an album.",
			"No, no, not like that. The the end.",
			"Hmm. The sum was umber.",
		] {
			assert_eq!(tidied(spoken), spoken);
		}
	}

	// spec: DIC#putting-a-transcript-in-the-document
	#[test]
	fn the_authors_changes_go_above_the_transcript_and_the_tidying() {
		let transcript = "Um, so it was, uh, cold.";
		let mut doc = dictated(transcript);
		assert!(!doc.view().can_undo);
		assert_eq!(doc.undo_edit(), Err(Refusal::NothingToUndo));
		doc.type_change(0, 0, "And ", 2, None).expect("typed");
		let [_, fillers, own] = doc.stack()[..] else {
			panic!("three layers");
		};
		assert_eq!(doc.active_layer(), Some(own));
		doc.undo_edit().expect("undone");
		assert_eq!(doc.undo_edit(), Err(Refusal::NothingToUndo));
		doc.change_state(fillers, false, false).expect("unapplied");
		assert_eq!(doc.view().text, transcript);
		assert_eq!(doc.dictate(0, "No.", 3), Err(Refusal::NotEditable));

		let saved = doc.save().expect("saved");
		assert_eq!(Document::restore(&saved).as_ref(), Ok(&doc));
	}

	// spec: DIC#putting-a-transcript-in-the-document
	#[test]
	fn a_transcript_is_set_apart_from_what_is_around_it() {
		for (text, at, written) in [
			("He left.", 8, "He left. It was cold."),
			(
				"He left. She stayed.",
				9,
				"He left. It was cold. She stayed.",
			),
			(
				"He left. She stayed.",
				8,
				"He left. It was cold. She stayed.",
			),
			("He left.\n", 9, "He left.\nIt was cold."),
			("“”", 1, "“It was cold.”"),
			("éé", 1, "é It was cold. é"),
		] {
			let mut doc = Document::new();
			doc.type_change(0, 0, text, 1, None).expect("typed");
			let ops = doc.dictate(at, "It was, um, cold.\n", 2).expect("dictated");
			assert_eq!(doc.view().text, written);
			assert_eq!(doc.stack().len(), 3);

			let mut other = Document::new();
			other.type_change(0, 0, text, 1, None).expect("typed");
			for op in &ops {
				other.apply(op).expect("followed");
			}
			assert_eq!(other, doc);
		}
	}

	// spec: DIC#fillers
	#[test]
	fn a_transcript_without_fillers_has_no_layer_for_them() {
		assert_eq!(dictated("It was cold.").stack().len(), 1);
	}

	proptest! {
		// spec: DIC#fillers
		#[test]
		fn only_fillers_go(parts in prop::collection::vec(
			prop::sample::select(vec!["um", "Uh", "uh-huh", "She", "é", ",", ".", "...", " ", "\"", "—"]),
			0..24,
		)) {
			let words = |text: &str| -> Vec<String> {
				text.split(|c| !in_word(c))
					.filter(|w| !w.is_empty() && !is_filler(&w.chars().collect::<Vec<_>>()))
					.map(str::to_lowercase)
					.collect()
			};
			let spoken = parts.concat();
			prop_assume!(!spoken.trim().is_empty());
			let written = tidied(&spoken);
			prop_assert_eq!(words(&spoken), words(&written));
			let left = written
				.split(|c| !in_word(c))
				.any(|w| is_filler(&w.chars().collect::<Vec<_>>()));
			prop_assert!(!left, "{:?} became {:?}", spoken, written);
		}
	}
}
