//! Writes documents out in the forms other programs read, keeping what each has a way to say.

use std::{collections::BTreeMap, io};

use ashling_core::{LINE, PARAGRAPH, SCENE_BREAK, Setting, Styled, Written};

mod latex;
mod markdown;
mod office;
mod typst;

/// A form a document can be exported in.
// spec: DOC#formatted-forms
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
	Plain,
	Markdown,
	Latex,
	Typst,
	Word,
	OpenDocument,
}

impl Form {
	/// The form files with this extension are in.
	pub fn of(extension: &str) -> Option<Self> {
		Some(match extension {
			"txt" => Self::Plain,
			"md" => Self::Markdown,
			"tex" => Self::Latex,
			"typ" => Self::Typst,
			"docx" => Self::Word,
			"odt" => Self::OpenDocument,
			_ => return None,
		})
	}
}

/// The contents of a file with the text written, looking as the `style` of documents says.
pub fn export(
	written: &Written,
	title: &str,
	style: &BTreeMap<String, String>,
	form: Form,
) -> io::Result<Vec<u8>> {
	let manuscript = || Manuscript::new(written, title, style);
	Ok(match form {
		Form::Plain => ashling_core::to_plain(&written.text).into_bytes(),
		Form::Markdown => markdown::write(&manuscript()).into_bytes(),
		Form::Latex => latex::write(&manuscript()).into_bytes(),
		Form::Typst => typst::write(&manuscript()).into_bytes(),
		Form::Word => office::docx::write(&manuscript())?,
		Form::OpenDocument => office::odt::write(&manuscript())?,
	})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Font {
	Serif,
	Sans,
	Mono,
	Hand,
}

/// What there is to say of how text looks.
// spec: FMT#formatting-of-text
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Look {
	bold: bool,
	italic: bool,
	underline: bool,
	strike: bool,
	small_caps: bool,
	font: Option<Font>,
}

impl Look {
	fn new(settings: &[Setting]) -> Self {
		let mut look = Self::default();
		for Setting { setting, value } in settings {
			match (setting.as_str(), value.as_str()) {
				("weight", "bold") => look.bold = true,
				("slant", "italic") => look.italic = true,
				("underline", "single") => look.underline = true,
				("strike", "single") => look.strike = true,
				("caps", "small") => look.small_caps = true,
				("font", "serif") => look.font = Some(Font::Serif),
				("font", "sans") => look.font = Some(Font::Sans),
				("font", "mono") => look.font = Some(Font::Mono),
				("font", "hand") => look.font = Some(Font::Hand),
				_ => {}
			}
		}
		look
	}

	/// What this has that `other` doesn't.
	fn beyond(self, other: Self) -> Self {
		Self {
			bold: self.bold && !other.bold,
			italic: self.italic && !other.italic,
			underline: self.underline && !other.underline,
			strike: self.strike && !other.strike,
			small_caps: self.small_caps && !other.small_caps,
			font: self.font.filter(|_| self.font != other.font),
		}
	}

	/// What this lacks that `other` has, and has nothing else in place of.
	fn lacks(self, other: Self) -> Self {
		Self {
			font: other.font.filter(|_| self.font.is_none()),
			..other.beyond(self)
		}
	}
}

/// Text that looks the same throughout.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
	text: String,
	/// The place among the named styles of the one it has.
	named: Option<usize>,
	look: Look,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Block {
	Text(Vec<Run>),
	Chapter(Vec<Run>),
	Section(Vec<Run>),
	SceneBreak,
}

struct Named {
	name: String,
	look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneBreak {
	Line,
	Asterism,
	Stars,
	Space,
}

/// A document as what it means to someone reading it.
struct Manuscript {
	title: String,
	blocks: Vec<Block>,
	styles: Vec<Named>,
	/// Whether paragraphs are set apart by an indent and not a gap.
	indent: bool,
	scene_break: SceneBreak,
}

impl Manuscript {
	fn new(written: &Written, title: &str, style: &BTreeMap<String, String>) -> Self {
		let setting = |name: &str| style.get(name).map(String::as_str);
		let looks: Vec<Look> = written.dressed.iter().map(|d| Look::new(&d.look)).collect();
		let mut blocks = Vec::new();
		let mut runs: Vec<Run> = Vec::new();
		let mut start = 0;
		let mut next = 0;
		let chars = written.text.chars().map(Some).chain([None]);
		for (at, c) in chars.enumerate() {
			let Some(c) = c.filter(|&c| c != PARAGRAPH) else {
				let runs = std::mem::take(&mut runs);
				blocks.push(block(runs, &written.paragraphs, start));
				start = at + 1;
				continue;
			};
			if c.is_control() && c != '\t' {
				continue;
			}
			while written.dressed.get(next).is_some_and(|d| d.to <= at) {
				next += 1;
			}
			let dressed = written.dressed.get(next).filter(|d| d.from <= at);
			let look = dressed.map_or_else(Look::default, |_| looks[next]);
			let style = dressed.and_then(|d| d.style);
			let named = style.and_then(|s| written.styles.iter().position(|n| n.style == s));
			match runs.last_mut() {
				Some(run) if run.look == look && run.named == named => run.text.push(c),
				_ => runs.push(Run {
					text: c.into(),
					named,
					look,
				}),
			}
		}
		let styles = written.styles.iter().map(|n| Named {
			name: n.name.clone(),
			look: Look::new(&n.look),
		});
		Self {
			title: title.to_owned(),
			blocks,
			styles: styles.collect(),
			// spec: FMT#document-style
			indent: setting("paragraphs") == Some("indent"),
			scene_break: match setting("sceneBreaks") {
				Some("asterism") => SceneBreak::Asterism,
				Some("stars") => SceneBreak::Stars,
				Some("space") => SceneBreak::Space,
				_ => SceneBreak::Line,
			},
		}
	}

	/// How the named style of some text looks.
	fn base(&self, run: &Run) -> Look {
		run.named
			.map_or_else(Look::default, |n| self.styles[n].look)
	}

	/// The named style to give a run where it can't then be told to leave out part of its look, and
	/// the look to give it besides.
	fn additions(&self, run: &Run) -> (Option<usize>, Look) {
		let base = self.base(run);
		match run.named {
			Some(n) if run.look.lacks(base) == Look::default() => (Some(n), run.look.beyond(base)),
			_ => (None, run.look),
		}
	}

	fn has_handwriting(&self) -> bool {
		let mut looks: Vec<Look> = self.styles.iter().map(|n| n.look).collect();
		for block in &self.blocks {
			if let Block::Text(runs) | Block::Chapter(runs) | Block::Section(runs) = block {
				looks.extend(runs.iter().map(|run| run.look));
			}
		}
		looks.iter().any(|look| look.font == Some(Font::Hand))
	}

	/// Each block, and whether it is text that needs no indent where the others have one.
	fn blocks(&self) -> impl Iterator<Item = (&Block, bool)> {
		let mut first = true;
		self.blocks.iter().map(move |block| {
			let was = first;
			first = !matches!(block, Block::Text(_));
			(block, was)
		})
	}
}

fn block(runs: Vec<Run>, paragraphs: &[Styled], start: usize) -> Block {
	// spec: FMT#scene-breaks
	if let [run] = &*runs
		&& run.text.chars().eq([SCENE_BREAK])
	{
		return Block::SceneBreak;
	}
	let heading = paragraphs
		.iter()
		.find(|s| s.from == start && s.property == "heading");
	match heading.map(|s| s.value.as_str()) {
		Some("1") => Block::Chapter(runs),
		Some("2") => Block::Section(runs),
		_ => Block::Text(runs),
	}
}

/// The parts of a run between new lines.
fn lines(run: &Run) -> impl Iterator<Item = &str> {
	run.text.split(LINE)
}
