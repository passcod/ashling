//! Documents made from transcripts of speech.

use std::ops::Range;

use crate::{
	document::{Document, Refusal},
	layer::Kind,
	op::Op,
};

impl Document {
	/// Makes a document from a transcript, tidied in layers above it.
	// spec: DIC#document-from-a-transcript
	pub fn dictated(transcript: &str, now: u64) -> Result<Self, Refusal> {
		let mut doc = Self::new();
		if transcript.is_empty() {
			return Ok(doc);
		}
		doc.apply(&new_layer(Some("Transcript"), now))?;
		doc.apply(&change(0..0, transcript.to_owned(), now))?;
		let fillers = without_fillers(transcript);
		if !fillers.is_empty() {
			doc.apply(&new_layer(Some("Fillers"), now))?;
			for (range, text) in fillers.into_iter().rev() {
				doc.apply(&change(range, text, now))?;
			}
		}
		doc.apply(&new_layer(None, now))?;
		Ok(doc)
	}
}

fn new_layer(name: Option<&str>, at: u64) -> Op {
	Op::NewLayer {
		kind: Kind::Transformation,
		floating: false,
		name: name.map(str::to_owned),
		at,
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

	fn tidied(transcript: &str) -> String {
		let doc = Document::dictated(transcript, 1).expect("document");
		doc.export().expect("computable")
	}

	// spec: DIC#fillers
	#[test]
	fn fillers_go_with_what_set_them_apart() {
		for (spoken, written) in [
			("Um, so it began.", "So it began."),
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

	// spec: DIC#document-from-a-transcript
	#[test]
	fn the_transcript_is_beneath_the_tidying_and_the_authors_changes() {
		let transcript = "Um, so it was, uh, cold.";
		let mut doc = Document::dictated(transcript, 1).expect("document");
		let [_, fillers, own] = doc.stack()[..] else {
			panic!("three layers");
		};
		doc.type_change(0, 0, "And ", 2, None).expect("typed");
		assert_eq!(doc.active_layer(), Some(own));
		doc.undo_edit().expect("undone");
		doc.change_state(fillers, false, false).expect("unapplied");
		assert_eq!(doc.view().text, transcript);
	}

	// spec: DIC#fillers
	#[test]
	fn a_transcript_without_fillers_has_no_layer_for_them() {
		let doc = Document::dictated("It was cold.", 1).expect("document");
		assert_eq!(doc.stack().len(), 2);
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
			let written = tidied(&spoken);
			prop_assert_eq!(words(&spoken), words(&written));
			let left = written
				.split(|c| !in_word(c))
				.any(|w| is_filler(&w.chars().collect::<Vec<_>>()));
			prop_assert!(!left, "{:?} became {:?}", spoken, written);
		}
	}
}
