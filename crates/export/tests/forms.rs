//! What each form keeps of a document, and that nothing in the text is read as markup.

use std::{
	collections::BTreeMap,
	io::{Cursor, Read},
};

use ashling_core::{Document, Setting, Styled};
use ashling_export::{Form, export};
use proptest::prelude::*;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use zip::ZipArchive;

fn styled(from: usize, to: usize, property: &str, value: &str) -> Styled {
	Styled {
		from,
		to,
		paragraph: from == to,
		property: property.into(),
		value: value.into(),
	}
}

fn document(text: &str, styled: Vec<Styled>) -> Document {
	let mut doc = Document::new();
	if !text.is_empty() {
		doc.type_change(0, 0, text, 0, None).expect("typed");
	}
	for s in styled {
		// Nothing changes where it's formatted so already.
		let _ = doc.format(vec![s], 0);
	}
	doc
}

fn exported(doc: &Document, form: Form, style: &[(&str, &str)]) -> Vec<u8> {
	let style: BTreeMap<String, String> = style
		.iter()
		.map(|&(k, v)| (k.to_owned(), v.to_owned()))
		.collect();
	let written = doc.written(&[]).expect("all there");
	export(&written, "A <title>", &style, form).expect("exported")
}

fn text(doc: &Document, form: Form, style: &[(&str, &str)]) -> String {
	String::from_utf8(exported(doc, form, style)).expect("text")
}

fn markdown(text_: &str, styled: Vec<Styled>) -> String {
	text(&document(text_, styled), Form::Markdown, &[])
}

/// A chapter with the ship speaking, a scene break and a line broken in two.
fn story() -> Document {
	let mut doc = document(
		"One & only\nShe said: go.\nHull breach.\n\u{2042}\nLater,\u{2028}much later.",
		vec![
			styled(0, 0, "heading", "1"),
			styled(21, 23, "slant", "italic"),
		],
	);
	let look = vec![
		Setting::from(("font", "mono")),
		Setting::from(("slant", "italic")),
	];
	doc.name_style(None, "Ship's <voice>", look).expect("named");
	doc.format(vec![styled(25, 36, "style", "0")], 0)
		.expect("formatted");
	doc.format(vec![styled(25, 29, "slant", "none")], 0)
		.expect("formatted");
	doc
}

// spec: DOC#formatted-forms
#[test]
fn markdown_keeps_what_it_can() {
	assert_eq!(
		text(&story(), Form::Markdown, &[]),
		"# One & only\n\nShe said: *go*.\n\n`Hull` <em>`breach`</em>.\n\n* * *\n\nLater,\\\nmuch later.\n"
	);
	assert_eq!(
		markdown(
			"a bold move, he said",
			vec![styled(1, 12, "weight", "bold")]
		),
		"a **bold move,** he said\n"
	);
	assert_eq!(
		markdown("unbelievable", vec![styled(2, 9, "slant", "italic")]),
		"un<em>believa</em>ble\n"
	);
	assert_eq!(
		markdown("1. *Not* a list\n# nor this", vec![]),
		"1\\. \\*Not\\* a list\n\n\\# nor this\n"
	);
	assert_eq!(markdown("", vec![]), "");
}

// spec: DOC#formatted-forms
#[test]
fn latex_has_a_command_for_each_named_style() {
	let tex = text(&story(), Form::Latex, &[("sceneBreaks", "stars")]);
	for part in [
		"\\usepackage{parskip}",
		"\\newcommand{\\styleShipsVoice}[1]{\\texttt{\\textit{#1}}}",
		"\\chapter*{One \\& only}",
		"She said: \\textit{go}.",
		"\\texttt{Hull}\\styleShipsVoice{ breach}.",
		"*\\quad*\\quad*",
		"\n\\scenebreak\n",
		"Later,\\newline\nmuch later.",
	] {
		assert!(tex.contains(part), "{part} in {tex}");
	}
	let tex = text(&story(), Form::Latex, &[("paragraphs", "indent")]);
	assert!(!tex.contains("parskip"));
	assert!(tex.contains("\\noindent She said") && tex.contains("\\noindent Later"));
	assert!(!tex.contains("\\noindent \\texttt{Hull"));
}

fn file(archive: Vec<u8>, name: &str) -> String {
	let mut archive = ZipArchive::new(Cursor::new(archive)).expect("a zip archive");
	let mut contents = String::new();
	let mut file = archive.by_name(name).expect("in the archive");
	file.read_to_string(&mut contents).expect("text");
	contents
}

// spec: DOC#formatted-forms
#[test]
fn word_has_named_styles_and_headings_of_its_own() {
	let docx = exported(&story(), Form::Word, &[]);
	let styles = file(docx.clone(), "word/styles.xml");
	for part in [
		r#"w:styleId="Named0"><w:name w:val="Ship's &lt;voice&gt;"/>"#,
		r#"w:styleId="Heading1"><w:name w:val="heading 1"/>"#,
		r#"w:ascii="Courier New""#,
	] {
		assert!(styles.contains(part), "{part} in {styles}");
	}
	assert!(file(docx.clone(), "docProps/core.xml").contains("A &lt;title&gt;"));
	let document = file(docx, "word/document.xml");
	for part in [
		r#"<w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr></w:rPr><w:t xml:space="preserve">One &amp; only</w:t>"#,
		r#"<w:rStyle w:val="Named0"/><w:i w:val="0"/></w:rPr><w:t xml:space="preserve">Hull</w:t>"#,
		r#"<w:rStyle w:val="Named0"/></w:rPr><w:t xml:space="preserve"> breach</w:t>"#,
		r#"<w:br/>"#,
	] {
		assert!(document.contains(part), "{part} in {document}");
	}
}

// spec: DOC#formatted-forms
#[test]
fn opendocument_has_named_styles_and_headings_of_its_own() {
	let odt = exported(&story(), Form::OpenDocument, &[]);
	// Programs tell what the file is by these being at the start of it as they are.
	assert_eq!(
		&odt[30..77],
		b"mimetypeapplication/vnd.oasis.opendocument.text"
	);
	let styles = file(odt.clone(), "styles.xml");
	assert!(styles.contains(r#"style:display-name="Ship's &lt;voice&gt;""#));
	let content = file(odt, "content.xml");
	for part in [
		r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">One &amp; only</text:h>"#,
		r#"<text:span text:style-name="Named0"><text:span text:style-name="T1">Hull</text:span></text:span><text:span text:style-name="Named0"> breach</text:span>"#,
		"Later,<text:line-break/>much later.",
	] {
		assert!(content.contains(part), "{part} in {content}");
	}
}

/// Each character but space that a CommonMark reader finds, by paragraph, with its marks.
fn read(markdown: &str) -> Vec<(String, Vec<(char, String)>)> {
	let mut blocks: Vec<(String, Vec<(char, String)>)> = Vec::new();
	let mut marks: Vec<&str> = Vec::new();
	let put = |blocks: &mut Vec<(String, Vec<(char, String)>)>, text: &str, marks: &[&str]| {
		let mut marks = marks.to_vec();
		marks.sort_unstable();
		marks.dedup();
		let chars = text.chars().filter(|c| !c.is_whitespace());
		let block = &mut blocks.last_mut().expect("in a block").1;
		block.extend(chars.map(|c| (c, marks.concat())));
	};
	for event in Parser::new_ext(markdown, Options::ENABLE_STRIKETHROUGH) {
		match event {
			Event::Start(Tag::Paragraph) => blocks.push(("p".into(), Vec::new())),
			Event::Start(Tag::Heading { level, .. }) => {
				blocks.push((level.to_string(), Vec::new()));
			}
			Event::Rule => blocks.push(("scene".into(), Vec::new())),
			Event::Start(Tag::Strong) => marks.push("b"),
			Event::Start(Tag::Emphasis) => marks.push("i"),
			Event::Start(Tag::Strikethrough) => marks.push("s"),
			Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) => {
				marks.pop();
			}
			Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => {
				assert!(marks.is_empty(), "{markdown}");
			}
			Event::InlineHtml(tag) => match &*tag {
				"<strong>" => marks.push("b"),
				"<em>" => marks.push("i"),
				"<del>" => marks.push("s"),
				"<u>" => marks.push("u"),
				"<code>" => marks.push("m"),
				"</strong>" | "</em>" | "</del>" | "</u>" | "</code>" => {
					marks.pop();
				}
				other => panic!("{other} in {markdown}"),
			},
			Event::Text(text) => put(&mut blocks, &text, &marks),
			Event::Code(text) => {
				marks.push("m");
				put(&mut blocks, &text, &marks);
				marks.pop();
			}
			Event::SoftBreak | Event::HardBreak => {}
			other => panic!("{other:?} in {markdown}"),
		}
	}
	blocks
}

const MARKS: [(&str, &str, &str); 5] = [
	("weight", "bold", "b"),
	("slant", "italic", "i"),
	("strike", "single", "s"),
	("underline", "single", "u"),
	("font", "mono", "m"),
];

proptest! {
	#![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

	// spec: DOC#formatted-forms
	#[test]
	fn markdown_reads_as_it_was_written(
		text in "([a-c1 ]|[ .“)>#*_`~\\[\\]<&\\-+=:|!\\\\;\t\u{2028}é]|\n){0,24}",
		parts in proptest::collection::vec((0..24usize, 1..8usize, 0..5usize), 0..6),
		headings in proptest::collection::vec((0..24usize, "[12]"), 0..2),
	) {
		let length = text.chars().count();
		let mut formats = Vec::new();
		for (from, long, mark) in parts {
			let (property, value, _) = MARKS[mark];
			if from < length {
				formats.push(styled(from, (from + long).min(length), property, value));
			}
		}
		formats.extend(headings.iter().map(|(at, level)| styled(*at.min(&length), *at.min(&length), "heading", level)));
		let doc = document(&text, formats);
		let view = doc.view();
		let mut expected = Vec::new();
		let mut at = 0;
		for paragraph in text.split('\n') {
			let heading = view.styled.iter().find(|s| s.paragraph && s.from == at);
			let kind = heading.map_or_else(|| "p".to_owned(), |h| format!("h{}", h.value));
			let chars: Vec<(char, String)> = paragraph.chars().enumerate().map(|(i, c)| {
				let mut marks: Vec<&str> = MARKS.iter().filter(|(property, _, _)| {
					view.styled.iter().any(|s| s.property == *property && s.from <= at + i && at + i < s.to)
				}).map(|m| m.2).collect();
				marks.sort_unstable();
				(c, marks.concat())
			}).filter(|(c, _)| !c.is_whitespace()).collect();
			at += paragraph.chars().count() + 1;
			if !chars.is_empty() {
				expected.push((kind, chars));
			}
		}
		let written = self::text(&doc, Form::Markdown, &[]);
		prop_assert_eq!(read(&written), expected, "{}", written);
	}
}
