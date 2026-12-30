use ashling_core::{Clipping, Document, Kind, Refusal, Setting, Styled, Unreadable};

use crate::Doc;

fn part(from: usize, to: usize, property: &str, value: &str) -> Styled {
	Styled {
		from,
		to,
		paragraph: false,
		property: property.into(),
		value: value.into(),
	}
}

fn paragraph(at: usize, value: &str) -> Styled {
	Styled {
		paragraph: true,
		..part(at, at, "heading", value)
	}
}

impl Doc {
	fn format(&mut self, styled: Styled) {
		self.tick(10);
		let ops = self.doc.format(vec![styled], self.now).expect("formatted");
		self.log(ops);
	}

	/// The formatted parts of the text, as `property=value:text`.
	fn styled(&self) -> Vec<String> {
		let view = self.doc.view();
		let text: Vec<char> = view.text.chars().collect();
		let styled = view.styled.iter().filter(|s| !s.paragraph);
		styled
			.map(|s| {
				let part: String = text[s.from..s.to].iter().collect();
				format!("{}={}:{part}", s.property, s.value)
			})
			.collect()
	}

	/// The text of each heading.
	fn headings(&self) -> Vec<String> {
		let view = self.doc.view();
		let text: Vec<char> = view.text.chars().collect();
		let styled = view.styled.iter().filter(|s| s.paragraph);
		styled
			.map(|s| text[s.from..].iter().take_while(|c| **c != '\n').collect())
			.collect()
	}

	fn layer_on(&mut self, name: &str) {
		self.tick(10);
		let ops = self
			.doc
			.start_layer(Kind::Transformation, false, Some(name.into()), self.now)
			.expect("started");
		self.log(ops);
	}

	fn apply(&mut self, layer: usize, applied: bool) {
		let id = self.doc.stack()[layer];
		let ops = self.doc.change_state(id, applied, false).expect("changed");
		self.log(ops);
	}

	fn check(&self) {
		assert_eq!(Document::replay(&self.log).expect("replays"), self.doc);
		let saved = self.doc.save().expect("saves");
		assert_eq!(Document::restore(&saved).expect("restores"), self.doc);
	}
}

/// Red strawberries, bold, and then green ones, each in its own layer.
fn strawberries() -> Doc {
	let mut d = Doc::with("some red strawberries here");
	d.layer_on("bold");
	d.format(part(5, 21, "weight", "bold"));
	d.layer_on("green");
	d.type_at(5, 8, "green");
	d
}

// spec: FMT#formatting-and-layers
#[test]
fn a_word_changed_in_a_bold_phrase_is_bold() {
	let mut d = strawberries();
	assert_eq!(d.styled(), ["weight=bold:green strawberries"]);
	d.apply(2, false);
	assert_eq!(d.styled(), ["weight=bold:red strawberries"]);
	d.apply(2, true);
	d.apply(1, false);
	assert_eq!(d.doc.view().text, "some green strawberries here");
	assert!(d.doc.view().hidden.is_empty());
	assert!(d.styled().is_empty());
	d.check();
}

// spec: FMT#formatting-and-layers
#[test]
fn a_fork_without_the_bold_keeps_the_rest() {
	let mut d = strawberries();
	d.apply(1, false);
	let ops = d.doc.fork_preview().expect("forked");
	d.log(ops);
	assert_eq!(d.doc.view().text, "some green strawberries here");
	assert!(d.styled().is_empty());
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn text_typed_is_formatted_as_the_character_before_it() {
	let mut d = Doc::with("a bold word");
	d.format(part(2, 6, "weight", "bold"));
	d.type_at(6, 6, "er");
	assert_eq!(d.styled(), ["weight=bold:bolder"]);
	d.type_at(2, 2, "very ");
	assert_eq!(d.styled(), ["weight=bold:bolder"]);
	d.type_at(9, 11, "D");
	assert_eq!(d.styled(), ["weight=bold:boDer"]);
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn text_typed_at_the_start_of_a_paragraph_is_formatted_as_what_follows() {
	let mut d = Doc::with("one\ntwo");
	d.format(part(4, 7, "slant", "italic"));
	d.type_at(4, 4, "x");
	assert_eq!(d.styled(), ["slant=italic:xtwo"]);
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn other_formatting_can_be_chosen_before_typing() {
	let mut d = Doc::with("a bold");
	d.format(part(2, 6, "weight", "bold"));
	d.tick(10);
	let plain = vec![part(6, 9, "weight", ""), part(6, 9, "slant", "italic")];
	let ops = d.doc.type_styled(6, 6, " no", plain, d.now, None);
	d.log(ops.expect("typed"));
	assert_eq!(d.styled(), ["slant=italic: no", "weight=bold:bold"]);
	d.undo();
	assert_eq!(d.doc.view().text, "a bold");
	assert_eq!(d.styled(), ["weight=bold:bold"]);
	d.redo();
	assert_eq!(d.styled(), ["slant=italic: no", "weight=bold:bold"]);
	d.check();
}

// spec: FMT#formatting-and-layers
#[test]
fn the_topmost_layer_wins_for_each_property() {
	let mut d = Doc::with("abcdef");
	d.format(part(0, 6, "font", "mono"));
	d.format(part(0, 6, "slant", "italic"));
	d.layer_on("upper");
	d.format(part(2, 4, "font", "hand"));
	d.format(part(4, 6, "slant", ""));
	assert_eq!(
		d.styled(),
		[
			"font=mono:ab",
			"font=hand:cd",
			"font=mono:ef",
			"slant=italic:abcd"
		]
	);
	d.apply(1, false);
	assert_eq!(d.styled(), ["font=mono:abcdef", "slant=italic:abcdef"]);
	d.apply(1, true);
	// Going back to what is beneath leaves nothing in the layer.
	d.format(part(4, 6, "slant", "italic"));
	d.format(part(2, 4, "font", "mono"));
	assert_eq!(d.doc.view().layers[1].formatted, 0);
	d.check();
}

// spec: FMT#formatting-and-layers
#[test]
fn formatting_is_undone_and_redone() {
	let mut d = Doc::with("abc");
	d.format(part(0, 2, "weight", "bold"));
	d.format(part(1, 3, "weight", ""));
	assert_eq!(d.styled(), ["weight=bold:a"]);
	d.undo();
	assert_eq!(d.styled(), ["weight=bold:ab"]);
	d.undo();
	assert!(d.styled().is_empty());
	assert_eq!(d.doc.view().text, "abc");
	d.redo();
	assert_eq!(d.styled(), ["weight=bold:ab"]);
	assert_eq!(
		d.doc.format(vec![part(0, 2, "weight", "bold")], d.now),
		Err(Refusal::Empty)
	);
	d.check();
}

// spec: FMT#formatting-and-layers
#[test]
fn deleting_and_undoing_brings_formatting_back() {
	let mut d = Doc::with("a bold word");
	d.format(part(2, 6, "weight", "bold"));
	d.type_at(1, 7, "");
	assert!(d.styled().is_empty());
	d.undo();
	assert_eq!(d.styled(), ["weight=bold:bold"]);
	d.check();
}

// spec: FMT#formatting-of-paragraphs
#[test]
fn a_heading_is_split_from_an_ordinary_paragraph() {
	for start in [0, 4] {
		let mut d = Doc::with(if start == 0 { "Title" } else { "one\nTitle" });
		d.format(paragraph(start, "1"));
		d.type_at(start + 5, start + 5, "\n");
		d.type_at(start + 6, start + 6, "x");
		assert_eq!(d.headings(), ["Title"]);
		d.type_at(start + 3, start + 3, "\n");
		assert_eq!(d.headings(), ["Tit"]);
		d.check();
	}
}

// spec: FMT#formatting-of-paragraphs
#[test]
fn paragraphs_put_in_front_of_a_heading_or_taken_away_leave_it_one() {
	for before in ["", "one\n"] {
		let mut d = Doc::with(&format!("{before}Title\ntwo"));
		let at = before.len();
		d.format(paragraph(at, "1"));
		d.type_at(at, at, "\n");
		assert_eq!(d.doc.view().text, format!("{before}\nTitle\ntwo"));
		assert_eq!(d.headings(), ["Title"]);
		d.type_at(at, at + 1, "");
		assert_eq!(d.doc.view().text, format!("{before}Title\ntwo"));
		assert_eq!(d.headings(), ["Title"]);
		d.type_at(at + 5, at + 6, "");
		assert_eq!(d.headings(), ["Titletwo"]);
		d.check();
	}
}

// spec: FMT#formatting-of-paragraphs
#[test]
fn every_paragraph_a_selection_touches_is_formatted() {
	let mut d = Doc::with("one\ntwo\nthree");
	d.format(Styled {
		to: 8,
		..paragraph(1, "2")
	});
	assert_eq!(d.headings(), ["one", "two"]);
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn copied_text_takes_its_formatting_with_it() {
	let mut source = Doc::with("Title\nsome text");
	source.format(paragraph(0, "1"));
	source.format(part(6, 10, "slant", "italic"));
	let styled = source.doc.styled(0, 11);

	let mut d = Doc::with("\nend");
	let ops = d.doc.paste(
		0,
		0,
		Clipping {
			text: "Title\nsome ".into(),
			styled,
			..Clipping::default()
		},
		d.now,
		None,
	);
	d.log(ops.expect("pasted"));
	assert_eq!(d.headings(), ["Title"]);
	assert_eq!(d.styled(), ["slant=italic:some"]);
	d.undo();
	assert!(d.headings().is_empty() && d.styled().is_empty());
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn part_of_a_heading_pasted_in_a_sentence_makes_no_heading() {
	let mut source = Doc::with("Title");
	source.format(paragraph(0, "1"));
	let mut d = Doc::with("a sentence");
	let ops = d.doc.paste(
		0,
		0,
		Clipping {
			text: "Title".into(),
			styled: source.doc.styled(0, 5),
			..Clipping::default()
		},
		d.now,
		None,
	);
	d.log(ops.expect("pasted"));
	assert!(d.headings().is_empty());
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn reverting_brings_back_text_as_it_was_formatted() {
	let mut d = Doc::with("a bold word");
	d.format(part(2, 6, "weight", "bold"));
	d.layer_on("cut");
	d.type_at(2, 6, "");
	d.layer_on("back");
	d.tick(10);
	let ops = d.doc.revert_area(d.doc.stack()[1], 0, d.now);
	d.log(ops.expect("reverted"));
	assert_eq!(d.doc.view().text, "a bold word");
	assert_eq!(d.styled(), ["weight=bold:bold"]);
	d.check();
}

// spec: FMT#formatting-of-text
#[test]
fn unknown_properties_are_kept() {
	let mut d = Doc::with("abc");
	d.format(part(0, 1, "blink", "slowly"));
	assert_eq!(d.styled(), ["blink=slowly:a"]);
	d.check();
}

// spec: SAV#file
#[test]
fn only_documents_that_need_it_are_saved_in_the_later_form() {
	let mut d = Doc::with("abc");
	assert!(d.doc.save().expect("saves").contains("\"version\":1"));
	let ops = d.doc.set_style("paragraphs", Some("indent")).expect("set");
	d.log(ops);
	let saved = d.doc.save().expect("saves");
	assert!(saved.contains("\"version\":2"));
	assert_eq!(d.doc.style()["paragraphs"], "indent");
	d.check();
	let ops = d.doc.set_style("paragraphs", None).expect("set");
	d.log(ops);
	assert!(d.doc.style().is_empty());
	d.format(part(0, 1, "weight", "bold"));
	d.undo();
	assert!(d.doc.save().expect("saves").contains("\"version\":2"));
	let later = saved.replace("\"version\":2", "\"version\":4");
	assert_eq!(Document::restore(&later), Err(Unreadable::Version(4)));
}

fn look(values: &[(&str, &str)]) -> Vec<Setting> {
	values.iter().map(|&v| Setting::from(v)).collect()
}

impl Doc {
	fn name(&mut self, style: Option<usize>, name: &str, values: &[(&str, &str)]) {
		let ops = self.doc.name_style(style, name, look(values));
		self.log(ops.expect("named"));
	}

	/// How each part of the text looks, as `name[property=value]:text`.
	fn dressed(&self) -> Vec<String> {
		let view = self.doc.view();
		let text: Vec<char> = view.text.chars().collect();
		let dressed = view.dressed.iter();
		dressed
			.map(|d| {
				let named = view.styles.iter().find(|n| Some(n.style) == d.style);
				let look: Vec<String> = d
					.look
					.iter()
					.map(|s| format!("{}={}", s.setting, s.value))
					.collect();
				let part: String = text[d.from..d.to].iter().collect();
				format!(
					"{}[{}]:{part}",
					named.map_or("", |n| &n.name),
					look.join(",")
				)
			})
			.collect()
	}
}

// spec: FMT#named-styles
#[test]
fn a_named_style_changes_everywhere_at_once() {
	let mut d = Doc::with("Hull breach. Crew asleep. Wake them.");
	d.name(None, " Ship ", &[("font", "mono"), ("slant", "italic")]);
	d.format(part(0, 12, "style", "0"));
	d.layer_on("later");
	d.format(part(26, 36, "style", "0"));
	d.format(part(5, 11, "slant", "none"));
	d.format(part(0, 4, "weight", "bold"));
	assert_eq!(
		d.dressed(),
		[
			"Ship[font=mono,slant=italic,weight=bold]:Hull",
			"Ship[font=mono,slant=italic]: ",
			"Ship[font=mono]:breach",
			"Ship[font=mono,slant=italic]:.",
			"Ship[font=mono,slant=italic]:Wake them.",
		]
	);
	d.name(Some(0), "The ship", &[("caps", "small")]);
	d.undo();
	assert_eq!(
		d.dressed(),
		[
			"The ship[caps=small]:Hull breach.",
			"The ship[caps=small]:Wake them."
		]
	);
	d.check();
}

// spec: FMT#named-styles
#[test]
fn a_removed_style_shows_nowhere_until_its_name_is_used_again() {
	let mut d = Doc::with("Hull breach.");
	d.name(None, "Ship", &[("font", "mono")]);
	d.name(None, "Letter", &[]);
	d.format(part(0, 4, "style", "0"));
	assert_eq!(
		d.doc.name_style(None, "Letter", vec![]),
		Err(Refusal::NameTaken)
	);
	assert_eq!(
		d.doc.name_style(Some(0), "Letter", vec![]),
		Err(Refusal::NameTaken)
	);
	assert_eq!(d.doc.name_style(None, " ", vec![]), Err(Refusal::Empty));
	let ops = d.doc.remove_style(0).expect("removed");
	d.log(ops);
	assert!(d.dressed().is_empty());
	assert_eq!(d.doc.remove_style(0), Err(Refusal::NoSuchStyle));
	d.name(None, "Ship", &[("font", "hand")]);
	assert_eq!(d.dressed(), ["Ship[font=hand]:Hull"]);
	d.check();
	assert!(d.doc.save().expect("saves").contains("\"version\":3"));
}

// spec: FMT#named-styles
#[test]
fn formatting_is_swapped_for_a_named_style_in_one_edit() {
	let mut d = Doc::with("Hull breach.");
	d.format(part(0, 4, "font", "mono"));
	d.name(None, "Ship", &[("font", "mono")]);
	d.tick(10);
	let swap = vec![part(0, 4, "font", ""), part(0, 4, "style", "0")];
	let ops = d.doc.format(swap, d.now).expect("formatted");
	d.log(ops);
	assert_eq!(d.styled(), ["style=0:Hull"]);
	d.undo();
	assert_eq!(d.styled(), ["font=mono:Hull"]);
	d.check();
}

// spec: FMT#text-put-in
#[test]
fn named_styles_go_with_copied_text() {
	let mut source = Doc::with("Hull breach.");
	source.name(None, "Letter", &[("font", "hand")]);
	source.name(None, "Ship", &[("font", "mono")]);
	source.format(part(0, 4, "style", "1"));
	source.format(part(5, 11, "style", "0"));
	let clipping = Clipping {
		text: "Hull breach.".into(),
		styled: source.doc.styled(0, 12),
		styles: source.doc.named_styles(),
		..Clipping::default()
	};

	let mut d = Doc::new();
	d.name(None, "Ship", &[("caps", "small")]);
	d.name(None, "Unrelated", &[]);
	for _ in 0..2 {
		let ops = d.doc.paste(0, 0, clipping.clone(), d.now, None);
		d.log(ops.expect("pasted"));
	}
	assert_eq!(d.doc.view().styles.len(), 3);
	assert_eq!(
		d.dressed()[..2],
		["Ship[caps=small]:Hull", "Letter[font=hand]:breach"]
	);
	d.check();
}

// spec: DOC#export
#[test]
fn paragraphs_keep_their_formatting_around_hidden_text() {
	let mut d = Doc::with("Note\nTitle\nText\nLast");
	d.format(paragraph(0, "2"));
	d.format(paragraph(5, "1"));
	d.format(part(5, 10, "weight", "bold"));
	d.layer(Kind::Classification, true);
	let notes = d.floating_top();
	d.declare_in(notes, "Note");
	let written = d.doc.written(&[notes]).expect("written");
	assert_eq!(written.text, "Title\nText\nLast");
	assert_eq!(written.paragraphs, [paragraph(0, "1")]);
	assert_eq!((written.dressed[0].from, written.dressed[0].to), (0, 5));
	d.declare_in(notes, "Title");
	let written = d.doc.written(&[notes]).expect("written");
	assert_eq!(written.text, "Text\nLast");
	assert!(written.paragraphs.is_empty());
}
