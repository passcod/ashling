use ashling_core::LINE;

use crate::{Block, Font, Manuscript, Run};

/// What Markdown can say of text, from the outside in where several apply to the same.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
	Strike,
	Bold,
	Italic,
	Underline,
	Code,
}

const MARKS: [Mark; 5] = [
	Mark::Strike,
	Mark::Bold,
	Mark::Italic,
	Mark::Underline,
	Mark::Code,
];

/// Text with the same marks that is all space or has none.
#[derive(Clone)]
struct Piece {
	text: String,
	marks: Vec<Mark>,
}

impl Piece {
	fn is_space(&self) -> bool {
		self.text.starts_with(char::is_whitespace)
	}
}

pub fn write(manuscript: &Manuscript) -> String {
	let blocks = manuscript.blocks.iter().filter_map(|block| {
		Some(match block {
			Block::SceneBreak => "* * *".to_owned(),
			Block::Text(runs) => paragraph(runs, false)?,
			Block::Chapter(runs) => format!("# {}", paragraph(runs, true)?),
			Block::Section(runs) => format!("## {}", paragraph(runs, true)?),
		})
	});
	let mut out = blocks.collect::<Vec<_>>().join("\n\n");
	if !out.is_empty() {
		out.push('\n');
	}
	out
}

/// A paragraph with something in it, on one line for a heading.
fn paragraph(runs: &[Run], heading: bool) -> Option<String> {
	let mut pieces = pieces(runs, heading);
	while pieces.first().is_some_and(Piece::is_space) {
		pieces.remove(0);
	}
	while pieces.last().is_some_and(Piece::is_space) {
		pieces.pop();
	}
	if pieces.is_empty() {
		return None;
	}
	let mut writer = Writer {
		pieces: &pieces,
		heading,
		out: String::new(),
	};
	writer.group(0, pieces.len(), &MARKS);
	Some(writer.out)
}

fn pieces(runs: &[Run], heading: bool) -> Vec<Piece> {
	let mut pieces: Vec<Piece> = Vec::new();
	for run in runs {
		let has = |mark: &Mark| match mark {
			Mark::Strike => run.look.strike,
			Mark::Bold => run.look.bold,
			Mark::Italic => run.look.italic,
			Mark::Underline => run.look.underline,
			Mark::Code => run.look.font == Some(Font::Mono),
		};
		let marks: Vec<Mark> = MARKS.into_iter().filter(has).collect();
		for c in run.text.chars() {
			let c = if heading && c == LINE { ' ' } else { c };
			match pieces.last_mut() {
				Some(last) if last.is_space() == c.is_whitespace() && last.marks == marks => {
					last.text.push(c);
				}
				_ => pieces.push(Piece {
					text: c.into(),
					marks: marks.clone(),
				}),
			}
		}
	}
	// Marks can't begin or end with space, so it only has those of the text on both sides.
	let mut i = 0;
	while i < pieces.len() {
		let to = (i..pieces.len()).find(|&n| !pieces[n].is_space());
		let to = to.unwrap_or(pieces.len());
		let before = i.checked_sub(1).map(|n| pieces[n].marks.clone());
		let after = pieces.get(to).map(|p| p.marks.clone());
		let mut both = before.unwrap_or_default();
		both.retain(|m| after.as_ref().is_some_and(|a| a.contains(m)));
		// One stretch of code can't change its other marks on the way.
		if after.is_some_and(|a| a.len() != both.len()) {
			both.retain(|m| *m != Mark::Code);
		}
		for space in &mut pieces[i..to] {
			space.marks.clone_from(&both);
		}
		i = to + 1;
	}
	pieces
}

struct Writer<'a> {
	pieces: &'a [Piece],
	heading: bool,
	out: String,
}

impl Writer<'_> {
	/// Writes pieces, the marks around them having been written.
	fn group(&mut self, from: usize, to: usize, marks: &[Mark]) {
		let Some((&mark, inner)) = marks.split_first() else {
			for i in from..to {
				self.text(i);
			}
			return;
		};
		let mut at = from;
		while at < to {
			let marked = self.pieces[at].marks.contains(&mark);
			let end = (at..to).find(|&i| self.pieces[i].marks.contains(&mark) != marked);
			let end = end.unwrap_or(to);
			if !marked {
				self.group(at, end, inner);
				at = end;
				continue;
			}
			let code = mark == Mark::Code;
			if code && self.is_plain_code(at, end) {
				self.out.push('`');
				let pieces = self.pieces[at..end].iter();
				self.out.extend(pieces.map(|p| p.text.as_str()));
				self.out.push('`');
				at = end;
				continue;
			}
			let clear = self.stands_apart(at, end);
			let (open, close) = match mark {
				Mark::Strike if clear => ("~~", "~~"),
				Mark::Strike => ("<del>", "</del>"),
				Mark::Bold if clear => ("**", "**"),
				Mark::Bold => ("<strong>", "</strong>"),
				Mark::Italic if clear => ("*", "*"),
				Mark::Italic => ("<em>", "</em>"),
				Mark::Underline => ("<u>", "</u>"),
				Mark::Code => ("<code>", "</code>"),
			};
			self.out.push_str(open);
			self.group(at, end, inner);
			self.out.push_str(close);
			at = end;
		}
	}

	/// Whether there is space on both sides, or punctuation that can't be taken for marks. Between
	/// letters, or against other marks, what the usual marks mean depends on too much.
	fn stands_apart(&self, from: usize, to: usize) -> bool {
		let ordinary = |piece: &Piece| piece.marks.is_empty();
		let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
		let within = &self.pieces[from..to];
		let first = &within[0];
		let last = &within[within.len() - 1];
		// Other marks can start or end where these do.
		let bare = |p: &Piece| {
			!p.marks
				.iter()
				.any(|m| [Mark::Code, Mark::Underline].contains(m))
		};
		let before = from.checked_sub(1).map(|i| &self.pieces[i]);
		let after = self.pieces.get(to);
		let before = before.is_none_or(|p| {
			p.is_space()
				|| (ordinary(p)
					&& !letter(p.text.chars().last())
					&& bare(first)
					&& letter(first.text.chars().next()))
		});
		let after = after.is_none_or(|p| {
			p.is_space()
				|| (ordinary(p)
					&& !letter(p.text.chars().next())
					&& bare(last)
					&& letter(last.text.chars().last()))
		});
		before && after
	}

	fn is_plain_code(&self, from: usize, to: usize) -> bool {
		!self.pieces[from..to]
			.iter()
			.any(|p| p.text.contains(['`', LINE]))
	}

	// spec: DOC#formatted-forms
	fn text(&mut self, i: usize) {
		let mut chars = self.pieces[i].text.chars().peekable();
		while let Some(c) = chars.next() {
			if c == LINE {
				self.out
					.truncate(self.out.trim_end_matches([' ', '\t']).len());
				self.out.push_str("\\\n");
				continue;
			}
			let line = self.out.rsplit('\n').next().unwrap_or_default();
			let starts = line.is_empty();
			if starts && [' ', '\t'].contains(&c) {
				continue;
			}
			let next = chars.peek().copied().or_else(|| {
				let next = self.pieces.get(i + 1)?;
				next.text.chars().next()
			});
			let markup = match c {
				'\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~' => true,
				'&' => next.is_some_and(|n| n.is_ascii_alphanumeric() || n == '#'),
				'#' => starts || self.heading,
				'>' | '+' | '-' | '=' | '|' | ':' => starts,
				'.' | ')' => !starts && line.bytes().all(|b| b.is_ascii_digit()),
				_ => false,
			};
			if markup {
				self.out.push('\\');
			}
			self.out.push(c);
		}
	}
}
