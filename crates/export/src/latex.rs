use std::fmt::Write as _;

use crate::{Block, Font, Look, Manuscript, Run, SceneBreak, lines};

pub fn write(manuscript: &Manuscript) -> String {
	let mut out = String::from(
		r"\documentclass[oneside]{book}
\usepackage{iftex}
\ifPDFTeX\usepackage[T1]{fontenc}\fi
\usepackage[normalem]{ulem}
",
	);
	// spec: FMT#document-style
	if !manuscript.indent {
		out.push_str("\\usepackage{parskip}\n");
	}
	out.push_str("\\pagestyle{plain}\n\n");
	let mark = match manuscript.scene_break {
		SceneBreak::Line => r"\rule{0.3\linewidth}{0.2pt}",
		SceneBreak::Asterism => r"\shortstack{*\\[-1ex]*\hspace{0.4em}*}",
		SceneBreak::Stars => r"*\quad*\quad*",
		SceneBreak::Space => r"\mbox{}",
	};
	let _ = writeln!(
		out,
		"\\newcommand{{\\scenebreak}}{{\\par\\bigskip{{\\centering {mark}\\par}}\\bigskip}}"
	);
	if manuscript.has_handwriting() {
		// There is no handwritten font that every installation has.
		out.push_str("% Put a handwritten font here if you have one.\n");
		out.push_str("\\newcommand{\\handwriting}[1]{\\textit{#1}}\n");
	}
	let commands = commands(manuscript);
	for (command, named) in commands.iter().zip(&manuscript.styles) {
		let (open, close) = around(named.look);
		let _ = writeln!(out, "\\newcommand{{\\{command}}}[1]{{{open}#1{close}}}");
	}
	out.push_str("\n\\begin{document}\n");
	for (block, unindented) in manuscript.blocks() {
		let text = |runs, breaks| paragraph(manuscript, &commands, runs, breaks);
		out.push('\n');
		match block {
			Block::SceneBreak => out.push_str("\\scenebreak"),
			Block::Chapter(runs) => {
				let _ = write!(out, "\\chapter*{{{}}}", text(runs, " "));
			}
			Block::Section(runs) => {
				let _ = write!(out, "\\section*{{{}}}", text(runs, " "));
			}
			Block::Text(runs) => {
				if manuscript.indent && unindented {
					out.push_str("\\noindent ");
				}
				match text(runs, "\\newline\n") {
					empty if empty.trim().is_empty() => out.push_str("\\mbox{}"),
					text => out.push_str(&text),
				}
			}
		}
		out.push('\n');
	}
	out.push_str("\n\\end{document}\n");
	out
}

/// The command for each named style, after its name.
// spec: DOC#formatted-forms
fn commands(manuscript: &Manuscript) -> Vec<String> {
	let mut commands: Vec<String> = Vec::new();
	for named in &manuscript.styles {
		let mut command = String::from("style");
		for word in named.name.split_whitespace() {
			let mut letters = word.chars().filter(char::is_ascii_alphabetic);
			command.extend(letters.next().map(|c| c.to_ascii_uppercase()));
			command.extend(letters);
		}
		while commands.contains(&command) || command == "style" {
			command.push('X');
		}
		commands.push(command);
	}
	commands
}

fn around(look: Look) -> (String, String) {
	let font = look.font.map(|font| match font {
		Font::Serif => "textrm",
		Font::Sans => "textsf",
		Font::Mono => "texttt",
		Font::Hand => "handwriting",
	});
	let commands = [
		look.underline.then_some("uline"),
		look.strike.then_some("sout"),
		font,
		look.bold.then_some("textbf"),
		look.italic.then_some("textit"),
		look.small_caps.then_some("textsc"),
	];
	let commands: Vec<&str> = commands.into_iter().flatten().collect();
	let open = commands.iter().map(|c| format!("\\{c}{{")).collect();
	(open, "}".repeat(commands.len()))
}

fn paragraph(manuscript: &Manuscript, commands: &[String], runs: &[Run], between: &str) -> String {
	let mut out = String::new();
	for run in runs {
		let base = manuscript.base(run);
		// A command can't be told to leave out part of its look.
		let command = run
			.named
			.filter(|_| run.look.lacks(base) == Look::default())
			.map(|n| &commands[n]);
		let own = command.map_or(run.look, |_| run.look.beyond(base));
		let (mut open, mut close) = around(own);
		if let Some(command) = command {
			open.insert_str(0, &format!("\\{command}{{"));
			close.push('}');
		}
		for (i, line) in lines(run).enumerate() {
			if i > 0 {
				out.push_str(between);
			}
			if !line.is_empty() {
				out.push_str(&open);
				escape(line, &mut out);
				out.push_str(&close);
			}
		}
	}
	out
}

// spec: DOC#formatted-forms
fn escape(text: &str, out: &mut String) {
	let mut before = ' ';
	for c in text.chars() {
		// Pairs that are set as one character.
		if (c == before && "-`',<>".contains(c)) || (c == '`' && "?!".contains(before)) {
			out.push_str("{}");
		}
		match c {
			'\\' => out.push_str("\\textbackslash{}"),
			'~' => out.push_str("\\textasciitilde{}"),
			'^' => out.push_str("\\textasciicircum{}"),
			'{' | '}' | '$' | '&' | '#' | '_' | '%' => {
				out.push('\\');
				out.push(c);
			}
			// Or they could be read as part of a command before them.
			'[' => out.push_str("{[}"),
			']' => out.push_str("{]}"),
			_ => out.push(c),
		}
		before = c;
	}
}
