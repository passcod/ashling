use std::fmt::Write as _;

use crate::{Block, Font, Look, Manuscript, Run, SceneBreak, lines};

const FONTS: &str = r#"#let serif = "Libertinus Serif"
#let sans = ("Arial", "Helvetica", "Liberation Sans")
#let mono = "DejaVu Sans Mono"
#let handwriting = ("Segoe Print", "Bradley Hand", "Comic Sans MS", "Comic Neue")
"#;

pub fn write(manuscript: &Manuscript) -> String {
	let title = manuscript.title.replace('\\', "\\\\").replace('"', "\\\"");
	let mut out = format!("#set document(title: \"{title}\")\n");
	// The quotes are as the author wrote them.
	out.push_str("#set smartquote(enabled: false)\n");
	// spec: FMT#document-style
	if manuscript.indent {
		out.push_str("#set par(first-line-indent: 1.5em, spacing: 0.65em)\n");
	}
	let mark = match manuscript.scene_break {
		SceneBreak::Line => "line(length: 30%, stroke: 0.5pt + gray)",
		SceneBreak::Asterism => "[\u{2042}]",
		SceneBreak::Stars => r"[\* #h(1em) \* #h(1em) \*]",
		SceneBreak::Space => "[~]",
	};
	let _ = writeln!(
		out,
		"#let scene-break = block(above: 2em, below: 2em, width: 100%, align(center, {mark}))"
	);
	out.push_str(FONTS);
	let functions = functions(manuscript);
	for (function, named) in functions.iter().zip(&manuscript.styles) {
		let (open, close) = around(named.look);
		let _ = writeln!(out, "#let {function}(body) = [{open}#body{close}]");
	}
	for (block, _) in manuscript.blocks() {
		let text = |runs, between| paragraph(manuscript, &functions, runs, between);
		out.push('\n');
		match block {
			Block::SceneBreak => out.push_str("#scene-break"),
			Block::Text(runs) => out.push_str(&text(runs, " \\\n")),
			Block::Chapter(runs) => {
				let _ = write!(out, "= {}", text(runs, " "));
			}
			Block::Section(runs) => {
				let _ = write!(out, "== {}", text(runs, " "));
			}
		}
		out.push('\n');
	}
	out
}

/// The function for each named style, after its name.
// spec: DOC#formatted-forms
fn functions(manuscript: &Manuscript) -> Vec<String> {
	let mut functions: Vec<String> = Vec::new();
	for named in &manuscript.styles {
		let mut function = String::from("style");
		for word in named.name.to_lowercase().split_whitespace() {
			// Not every letter can be in a name, but these can.
			let allowed = |c: &char| (c.is_alphabetic() && *c < '\u{250}') || c.is_ascii_digit();
			let word: String = word.chars().filter(allowed).collect();
			if !word.is_empty() {
				function.push('-');
				function.push_str(&word);
			}
		}
		while functions.contains(&function) || function == "style" {
			function.push_str("-x");
		}
		functions.push(function);
	}
	functions
}

fn around(look: Look) -> (String, String) {
	let font = look.font.map(|font| match font {
		Font::Serif => "#text(font: serif)[",
		Font::Sans => "#text(font: sans)[",
		Font::Mono => "#text(font: mono)[",
		Font::Hand => "#text(font: handwriting)[",
	});
	let functions = [
		look.underline.then_some("#underline["),
		look.strike.then_some("#strike["),
		font,
		look.bold.then_some("#strong["),
		look.italic.then_some("#emph["),
		look.small_caps.then_some("#smallcaps["),
	];
	let functions: Vec<&str> = functions.into_iter().flatten().collect();
	(functions.concat(), "]".repeat(functions.len()))
}

fn paragraph(manuscript: &Manuscript, functions: &[String], runs: &[Run], between: &str) -> String {
	let mut out = String::new();
	for run in runs {
		let (named, own) = manuscript.additions(run);
		let (mut open, mut close) = around(own);
		if let Some(function) = named.map(|n| &functions[n]) {
			open.insert_str(0, &format!("#{function}["));
			close.push(']');
		}
		for (i, line) in lines(run).enumerate() {
			if i > 0 {
				out.push_str(between);
			}
			if line.is_empty() {
				continue;
			}
			// These would carry on the call before them.
			let field = line
				.strip_prefix('.')
				.is_some_and(|name| name.starts_with(|c: char| c.is_alphabetic() || c == '_'));
			let carries_on = field || line.starts_with(['(', ';']);
			if open.is_empty() && out.ends_with(']') && carries_on {
				out.push(';');
			}
			out.push_str(&open);
			escape(line, &mut out);
			out.push_str(&close);
		}
	}
	if out.trim().is_empty() {
		// Otherwise there would be no paragraph.
		return "~".to_owned();
	}
	out
}

// spec: DOC#formatted-forms
fn escape(text: &str, out: &mut String) {
	let mut chars = text.char_indices().peekable();
	while let Some((at, c)) = chars.next() {
		let before = text[..at].trim_start();
		let next = chars.peek().map(|&(_, c)| c);
		let markup = match c {
			'\\' | '#' | '*' | '_' | '`' | '$' | '<' | '@' | '[' | ']' | '~' => true,
			'=' | '+' => before.is_empty(),
			'/' => before.is_empty() || matches!(next, Some('/' | '*')),
			'-' => {
				before.is_empty() || next.is_some_and(|n| matches!(n, '-' | '?') || n.is_numeric())
			}
			'.' => {
				next == Some('.')
					|| (!before.is_empty() && before.bytes().all(|b| b.is_ascii_digit()))
			}
			_ => false,
		};
		if markup {
			out.push('\\');
		}
		// Which would end the paragraph.
		out.push(if c == '\u{2029}' { ' ' } else { c });
	}
}
