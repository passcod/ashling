//! Putting transcripts of speech in the text.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices};

use crate::{
	atoms::AtomId,
	classified::Classified,
	document::{Document, Refusal},
	layer::{Content, Kind, LayerId},
	op::Op,
};

/// What the layers of a transcript are called.
pub(crate) const TRANSCRIPT: &str = "Transcript";
const FILLERS: &str = "Fillers";
const TIDIED: &str = "Tidied";

/// What an author says while dictating that isn't the text.
// spec: DIC#what-isnt-the-text
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum AsideKind {
	Note,
	Instruction,
	Marker,
	Spelling,
	Correction,
	Retake,
}

impl AsideKind {
	/// The name of the layer it's marked in.
	fn layer(self) -> &'static str {
		match self {
			Self::Note => "Notes",
			Self::Instruction | Self::Marker | Self::Spelling => "Instructions",
			Self::Correction | Self::Retake => "Retakes",
		}
	}
}

/// A sentence of a transcript that isn't the text, by character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct Aside {
	pub from: usize,
	pub to: usize,
	pub kind: AsideKind,
}

/// The sentences of a transcript, by character, without the space between them.
// spec: DIC#what-isnt-the-text
pub fn sentences(transcript: &str) -> Vec<Range<usize>> {
	let chars: Vec<char> = transcript.chars().collect();
	let mut sentences = Vec::new();
	let mut start = None;
	for (i, &c) in chars.iter().enumerate() {
		if c.is_whitespace() {
			continue;
		}
		let first = *start.get_or_insert(i);
		let apart = chars.get(i + 1).is_none_or(|c| c.is_whitespace());
		let mut end = chars[first..=i]
			.iter()
			.rev()
			.skip_while(|c| matches!(c, '"' | '”' | '\'' | '’' | ')'));
		// Trailing off isn't the end of one.
		let trails = end.clone().take(2).filter(|&&c| c == '.').count() == 2;
		// The number of something in a list goes with it.
		let number = i > first && chars[first..i].iter().all(char::is_ascii_digit);
		if apart && !trails && !number && end.next().is_some_and(|&c| matches!(c, '.' | '?' | '!'))
		{
			sentences.push(first..i + 1);
			start = None;
		}
	}
	if let Some(first) = start {
		let spare = chars.iter().rev().take_while(|c| c.is_whitespace()).count();
		sentences.push(first..chars.len() - spare);
	}
	sentences
}

impl Document {
	/// Puts a transcript in the text at `at`, tidied in layers above it. Where `more`
	/// is the layer of an earlier part of the same transcript, it goes in the same layers.
	/// `tidied` is what a model made of the transcript [without its fillers](spoken), if one was
	/// asked. Returns the operations to log.
	// spec: DIC#putting-a-transcript-in-the-document
	pub fn dictate(
		&mut self,
		at: usize,
		transcript: &str,
		tidied: Option<&str>,
		more: Option<LayerId>,
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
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
		let mut said = String::with_capacity(transcript.len() + 2);
		if before.is_some_and(|c| !c.is_whitespace() && !opens(c)) {
			said.push(' ');
		}
		let start = at + said.len();
		said.push_str(transcript);
		if after
			.next()
			.is_some_and(|c| c.is_alphanumeric() || opens(c))
		{
			said.push(' ');
		}

		// Without its layer, such as in a fork that left it out, the rest starts anew.
		let more = more.filter(|l| self.stack().contains(l) && self.layer(*l).finished);
		let mut ops = Vec::new();
		let mut next = LayerId(self.layers.len() as u32);
		let mut start_layer = |name, ops: &mut Vec<Op>| {
			ops.push(finished_layer(name, now));
			let started = next;
			next.0 += 1;
			started
		};
		let layer = more.unwrap_or_else(|| start_layer(TRANSCRIPT, &mut ops));
		ops.push(extend(layer, at..at, said, now));
		let heard = spoken(transcript);
		let tidied = tidied.map_or(Vec::new(), |tidied| changes(&heard, tidied.trim()));
		for (name, changes) in [(FILLERS, without_fillers(transcript)), (TIDIED, tidied)] {
			if changes.is_empty() {
				continue;
			}
			let above = more
				.and_then(|l| self.above(l, name))
				.unwrap_or_else(|| start_layer(name, &mut ops));
			for (range, text) in changes.into_iter().rev() {
				let range = start + range.start..start + range.end;
				ops.push(extend(above, range, text, now));
			}
		}
		self.run(ops)
	}

	/// The layer of the transcript put in last.
	pub fn transcript_layer(&self) -> Option<LayerId> {
		self.stack()
			.iter()
			.copied()
			.rev()
			.find(|&l| self.is_finished(l, TRANSCRIPT))
	}

	fn is_finished(&self, layer: LayerId, name: &str) -> bool {
		let layer = self.layer(layer);
		layer.finished && layer.name.as_deref() == Some(name)
	}

	/// The layer of this name that tidies a transcript, if it has one.
	fn above(&self, transcript: LayerId, name: &str) -> Option<LayerId> {
		let above = self
			.stack()
			.iter()
			.copied()
			.skip_while(|&l| l != transcript);
		above
			.skip(1)
			.take_while(|&l| !self.is_finished(l, TRANSCRIPT))
			.find(|&l| self.is_finished(l, name))
	}

	// spec: DIC#what-isnt-the-text
	/// Marks what isn't the text in a transcript that was put in. `marks` are in order and apart.
	/// Returns the operations to log, which are none if the transcript is no longer there.
	pub fn mark_asides(
		&mut self,
		transcript: &str,
		marks: &[Aside],
		now: u64,
	) -> Result<Vec<Op>, Refusal> {
		let trimmed = transcript.chars().take_while(|c| c.is_whitespace()).count();
		let transcript = transcript.trim();
		let length = transcript.chars().count();
		let Some(places) = self.transcribed(transcript) else {
			return Ok(Vec::new());
		};

		let mut areas: Vec<(&str, Range<usize>)> = Vec::new();
		let mut last = None;
		for mark in marks {
			let name = mark.kind.layer();
			let from = mark.from.saturating_sub(trimmed).min(length);
			let to = mark.to.saturating_sub(trimmed).min(length);
			if from >= to {
				continue;
			}
			match areas.last_mut() {
				// Next to each other, with nothing but the space between sentences.
				Some((before, area)) if *before == name && last == Some(mark.from) => {
					area.end = to;
				}
				_ => areas.push((name, from..to)),
			}
			last = Some(mark.to + 1);
		}

		let areas = areas
			.into_iter()
			.map(|(name, area)| Classified {
				layer: None,
				label: name.to_owned(),
				from: places[area.start].0,
				to: places[area.end - 1].1,
			})
			// All of it may have been left out since.
			.filter(|area| area.from < area.to)
			.collect();
		self.classify(areas, now)
	}

	/// How much of the text is before each character of the latest place a transcript says this, and
	/// how much is before what follows it.
	fn transcribed(&self, transcript: &str) -> Option<Vec<(usize, usize)>> {
		let wanted: Vec<char> = transcript.chars().collect();
		let ctx = self.ctx(false);
		let layer = ctx.layers.iter().rev().find_map(|layer| {
			let Content::Transformation { created, .. } = &layer.content else {
				return None;
			};
			if !layer.finished {
				return None;
			}
			let order = ctx.atoms.order().iter().copied();
			let said: Vec<AtomId> = order.filter(|a| created.contains(a)).collect();
			let last = said.len().checked_sub(wanted.len())?;
			let found = (0..=last).rev().find(|&from| {
				let here = said[from..].iter().map(|&a| ctx.atoms.char(a));
				wanted.iter().copied().eq(here.take(wanted.len()))
			})?;
			Some(said[found..found + wanted.len()].to_vec())
		})?;
		let shown = ctx.visible_indices();
		let place = |&a: &AtomId| {
			let index = ctx.atoms.index(a);
			let before = |index| shown.partition_point(|&i| i < index);
			(before(index), before(index + 1))
		};
		Some(layer.iter().map(place).collect())
	}
}

fn opens(c: char) -> bool {
	matches!(c, '“' | '‘' | '(' | '[' | '—')
}

pub(crate) fn finished_layer(name: &str, at: u64) -> Op {
	Op::NewLayer {
		kind: Kind::Transformation,
		floating: false,
		name: Some(name.to_owned()),
		at,
		finished: true,
	}
}

pub(crate) fn extend(layer: LayerId, range: Range<usize>, text: String, at: u64) -> Op {
	Op::Extend {
		layer,
		from: range.start,
		to: range.end,
		text,
		at,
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

pub(crate) fn in_word(c: char) -> bool {
	c.is_alphanumeric() || matches!(c, '-' | '\'' | '’')
}

fn ends_sentence(c: char) -> bool {
	matches!(c, '.' | '?' | '!' | '…')
}

/// A transcript without its fillers, which is what there is to tidy.
pub fn spoken(transcript: &str) -> String {
	let mut left: Vec<char> = transcript.trim().chars().collect();
	for (range, text) in without_fillers(transcript.trim()).into_iter().rev() {
		left.splice(range, text.chars());
	}
	left.into_iter().collect()
}

/// The words of a text, and whatever else is in it character by character.
fn pieces(text: &str) -> Vec<&str> {
	let mut pieces = Vec::new();
	let mut word = None;
	for (i, c) in text.char_indices() {
		if in_word(c) {
			word.get_or_insert(i);
			continue;
		}
		if let Some(from) = word.take() {
			pieces.push(&text[from..i]);
		}
		pieces.push(&text[i..i + c.len_utf8()]);
	}
	if let Some(from) = word {
		pieces.push(&text[from..]);
	}
	pieces
}

/// The changes that make one text of another, in order and apart, by character.
pub(crate) fn changes(from: &str, to: &str) -> Vec<(Range<usize>, String)> {
	let (from, to) = (pieces(from), pieces(to));
	let mut at = 0;
	let mut changes = Vec::new();
	for op in capture_diff_slices(Algorithm::Myers, &from, &to) {
		let length: usize = from[op.old_range()]
			.iter()
			.map(|piece| piece.chars().count())
			.sum();
		if op.tag() != DiffTag::Equal {
			changes.push((at..at + length, to[op.new_range()].concat()));
		}
		at += length;
	}
	changes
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
		doc.dictate(0, transcript, None, None, 1).expect("dictated");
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
		assert_eq!(
			doc.dictate(0, "No.", None, None, 3),
			Err(Refusal::NotEditable)
		);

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
			let ops = doc
				.dictate(at, "It was, um, cold.\n", None, None, 2)
				.expect("dictated");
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

	// spec: DIC#what-isnt-the-text
	#[test]
	fn sentences_end_at_a_mark_and_not_where_one_trails_off() {
		let text = " \"No?\" he said. Well... um, no! \"Go.\" At 3.5 or so";
		let chars: Vec<char> = text.chars().collect();
		let found: Vec<String> = sentences(text)
			.into_iter()
			.map(|s| chars[s].iter().collect())
			.collect();
		let expected = [
			"\"No?\"",
			"he said.",
			"Well... um, no!",
			"\"Go.\"",
			"At 3.5 or so",
		];
		assert_eq!(found, expected);
	}

	// spec: DIC#what-isnt-the-text
	#[test]
	fn the_number_of_something_in_a_list_goes_with_it() {
		let text = "Two of them. 3. In speed, 1. It was in 2005. No.";
		let chars: Vec<char> = text.chars().collect();
		let found: Vec<String> = sentences(text)
			.into_iter()
			.map(|s| chars[s].iter().collect())
			.collect();
		let expected = ["Two of them.", "3. In speed, 1.", "It was in 2005.", "No."];
		assert_eq!(found, expected);
	}

	// spec: DIC#tidying-with-a-model
	#[test]
	fn what_a_model_tidies_goes_in_a_layer_of_its_own() {
		let transcript = "Um, what? said Sukho. Because, uh, he left. Lee did.";
		let heard = spoken(transcript);
		assert_eq!(heard, "What? said Sukho. Because he left. Lee did.");
		let tidied = "\"What?\" said Zuko, because he left. Li did.";
		let mut doc = Document::new();
		doc.type_change(0, 0, "Before. After.", 0, None)
			.expect("typed");
		doc.dictate(8, transcript, Some(tidied), None, 1)
			.expect("dictated");
		assert_eq!(doc.view().text, format!("Before. {tidied} After."));
		let layer = doc.transcript_layer();
		let end = "Before. ".len() + tidied.len();
		doc.dictate(end, "Uh, no.", Some("\"No.\""), layer, 2)
			.expect("dictated");
		assert_eq!(doc.view().text, format!("Before. {tidied} \"No.\" After."));

		let named: Vec<String> = doc.view().layers.into_iter().map(|l| l.label).collect();
		assert_eq!(named[1..], ["Transcript", "Fillers", "Tidied"]);
		let top = *doc.stack().last().expect("a layer");
		doc.change_state(top, false, false).expect("unapplied");
		assert_eq!(doc.view().text, format!("Before. {heard} No. After."));
	}

	// spec: DIC#tidying-with-a-model
	#[test]
	fn a_part_can_be_the_first_with_fillers_or_to_be_tidied() {
		for (first, second) in [("One two.", "Um, three."), ("Um, one.", "Two.")] {
			let mut doc = Document::new();
			let tidy = |said: &str| format!("\"{}\"", spoken(said));
			doc.dictate(0, first, Some(&tidy(first)), None, 1)
				.expect("dictated");
			let end = doc.view().text.chars().count();
			let layer = doc.transcript_layer();
			let ops = doc
				.dictate(end, second, Some(&tidy(second)), layer, 2)
				.expect("dictated");
			assert!(!ops.is_empty());
			let expected = format!("{} {}", tidy(first), tidy(second));
			assert_eq!(doc.view().text, expected);
			let saved = Document::restore(&doc.save().expect("saved")).expect("restored");
			assert_eq!(saved.view(), doc.view());
		}
	}

	fn marked(doc: &mut Document, at: usize, spoken: &[(&str, Option<AsideKind>)]) {
		let transcript: Vec<_> = spoken.iter().map(|(s, _)| *s).collect();
		let transcript = transcript.join(" ");
		let marks: Vec<Aside> = sentences(&transcript)
			.into_iter()
			.zip(spoken)
			.filter_map(|(s, (_, kind))| {
				kind.map(|kind| Aside {
					from: s.start,
					to: s.end,
					kind,
				})
			})
			.collect();
		doc.dictate(at, &transcript, None, None, 1)
			.expect("dictated");
		// What is written before the marks are ready moves the transcript.
		doc.type_change(at, at, "So. ", 2, None).expect("typed");
		let ops = doc.mark_asides(&transcript, &marks, 3).expect("marked");
		assert!(!ops.is_empty());
		let ops = doc.mark_asides("Something else.", &marks, 4);
		assert_eq!(ops, Ok(Vec::new()));
	}

	fn areas(doc: &Document) -> Vec<(String, Vec<String>)> {
		let layers = doc.view().layers;
		let floating = layers.into_iter().filter(|l| l.floating);
		floating
			.map(|l| (l.label, l.areas.into_iter().map(|a| a.input).collect()))
			.collect()
	}

	// spec: DIC#what-isnt-the-text
	#[test]
	fn asides_are_marked_in_layers_the_whole_document_shares() {
		let mut doc = Document::new();
		marked(
			&mut doc,
			0,
			&[
				("Um, he left.", None),
				("Uh, is that right?", Some(AsideKind::Note)),
				("Check, um, later.", Some(AsideKind::Note)),
				("New paragraph.", Some(AsideKind::Instruction)),
				("She stayed.", None),
				("That's M E N G.", Some(AsideKind::Spelling)),
			],
		);
		let text =
			"So. He left. Is that right? Check later. New paragraph. She stayed. That's M E N G.";
		assert_eq!(doc.view().text, text);
		let notes = "Is that right? Check later.".to_owned();
		let instructions = vec!["New paragraph.".to_owned(), "That's M E N G.".to_owned()];
		assert_eq!(
			areas(&doc),
			[
				("Notes".to_owned(), vec![notes.clone()]),
				("Instructions".to_owned(), instructions.clone()),
			]
		);

		let end = text.chars().count();
		marked(
			&mut doc,
			end,
			&[
				("Hmm, no.", Some(AsideKind::Note)),
				("He, he left.", Some(AsideKind::Retake)),
			],
		);
		assert_eq!(
			areas(&doc),
			[
				("Notes".to_owned(), vec![notes, "Hmm, no.".to_owned()]),
				("Instructions".to_owned(), instructions),
				("Retakes".to_owned(), vec!["He, he left.".to_owned()]),
			]
		);
	}

	// spec: DIC#writing-while-recording
	#[test]
	fn passages_share_layers_whatever_is_written_meanwhile() {
		let mut doc = Document::new();
		doc.type_change(0, 0, "Before. After.", 0, None)
			.expect("typed");
		doc.dictate(8, "One.", None, None, 1).expect("dictated");
		let layer = doc.transcript_layer();
		assert_eq!(doc.view().text, "Before. One. After.");
		doc.type_change(0, 6, "Then", 2, None).expect("typed");
		doc.dictate(11, "Um, two, uh, three.", None, layer, 3)
			.expect("dictated");
		assert_eq!(doc.view().text, "Then. One. Two three. After.");
		let end = "Then. One. Two three. ".len();
		doc.type_change(end - 1, end - 1, " Mine.", 4, None)
			.expect("typed");
		doc.dictate(end - 1, "Um, four.", None, layer, 5)
			.expect("dictated");
		assert_eq!(doc.view().text, "Then. One. Two three. Four. Mine. After.");
		assert_eq!(doc.transcript_layer(), layer);

		let layers = doc.view().layers;
		let named = |name| {
			layers
				.iter()
				.filter(|l| l.label == name)
				.collect::<Vec<_>>()
		};
		assert_eq!((named("Transcript").len(), named("Fillers").len()), (1, 1));
		assert!(!named("Fillers")[0].active);
		let removed: Vec<_> = named("Fillers")[0]
			.areas
			.iter()
			.map(|a| &*a.input)
			.collect();
		assert_eq!(removed, ["Um, t", ", uh,", "Um, f"]);

		let marks = [Aside {
			from: 0,
			to: 9,
			kind: AsideKind::Note,
		}];
		doc.mark_asides("Um, four.", &marks, 6).expect("marked");
		assert_eq!(areas(&doc)[0].1, ["Four."]);

		// Another recording starts its own.
		doc.dictate(0, "Five.", None, None, 7).expect("dictated");
		assert_ne!(doc.transcript_layer(), layer);

		doc.undo_edit()
			.expect_err("nothing of the author's in the active layer");
		let saved = Document::restore(&doc.save().expect("saved")).expect("restored");
		assert_eq!(saved.view(), doc.view());
	}

	// spec: EDT#new-layers
	#[test]
	fn a_layer_can_be_renamed_even_if_the_editor_made_it() {
		let mut doc = dictated("Um, one.");
		let [transcript, fillers] = doc.stack()[..] else {
			panic!("two layers");
		};
		let labels = |doc: &Document| -> Vec<String> {
			doc.view().layers.into_iter().map(|l| l.label).collect()
		};
		let ops = doc
			.rename_layer(transcript, Some("Phone".into()))
			.expect("renamed");
		assert_eq!(labels(&doc), ["Phone", "Fillers"]);
		assert_eq!(doc.undo_edit(), Err(Refusal::NothingToUndo));
		let mut other = dictated("Um, one.");
		for op in &ops {
			other.apply(op).expect("followed");
		}
		assert_eq!(other, doc);
		let saved = Document::restore(&doc.save().expect("saved"));
		assert_eq!(saved.as_ref(), Ok(&doc));

		doc.rename_layer(fillers, None).expect("renamed");
		assert_ne!(labels(&doc)[1], "Fillers");
		let nowhere = doc.rename_layer(LayerId(9), None);
		assert_eq!(nowhere, Err(Refusal::NoSuchLayer));
	}

	// spec: STK#active-layer
	#[test]
	fn a_finished_layer_cant_be_made_to_change_what_is_above_it() {
		let mut doc = dictated("One two.");
		let layer = doc.transcript_layer().expect("a transcript");
		doc.type_change(4, 4, "and ", 2, None).expect("typed");
		let refused = doc.apply(&extend(layer, 0..6, String::new(), 3));
		assert_eq!(refused, Err(Refusal::NotActive));
		let own = doc.active_layer().expect("active");
		let refused = doc.apply(&extend(own, 0..0, "x".into(), 3));
		assert_eq!(refused, Err(Refusal::NotActive));
	}

	proptest! {
		// spec: DIC#tidying-with-a-model
		#[test]
		fn a_transcript_ends_up_as_it_was_tidied(
			said in "[A-Za-zé.,?! ]{1,24}(um, )?[a-z. ]{0,12}",
			tidied in "[A-Za-zé.,?!\" ]{0,40}",
		) {
			prop_assume!(!said.trim().is_empty());
			let mut doc = Document::new();
			doc.dictate(0, &said, Some(&tidied), None, 1).expect("dictated");
			prop_assert_eq!(doc.view().text, tidied.trim());
		}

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
