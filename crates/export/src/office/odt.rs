use std::{collections::BTreeMap, fmt::Write as _, io};

use super::{Difference, archive, escaped, family, names};
use crate::{Block, Font, Look, Manuscript, Run, SceneBreak, lines};

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const TYPE: &str = "application/vnd.oasis.opendocument.text";
const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.3""#;

pub fn write(manuscript: &Manuscript) -> io::Result<Vec<u8>> {
	archive(&[
		("mimetype", TYPE.to_owned()),
		("META-INF/manifest.xml", manifest()),
		("meta.xml", meta(manuscript)),
		("styles.xml", styles(manuscript)),
		("content.xml", content(manuscript)),
	])
}

fn manifest() -> String {
	let mut out = format!(
		r#"{DECLARATION}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="{TYPE}"/>"#
	);
	for file in ["meta.xml", "styles.xml", "content.xml"] {
		let _ = write!(
			out,
			r#"<manifest:file-entry manifest:full-path="{file}" manifest:media-type="text/xml"/>"#
		);
	}
	out.push_str("</manifest:manifest>");
	out
}

fn meta(manuscript: &Manuscript) -> String {
	let title = escaped(&manuscript.title);
	format!(
		"{DECLARATION}<office:document-meta {NAMESPACES}><office:meta><dc:title>{title}</dc:title></office:meta></office:document-meta>"
	)
}

/// What a style says of the look of text.
fn look((adds, lacks): Difference) -> String {
	let mut out = String::from("<style:text-properties");
	if let Some(font) = adds.font.or(lacks.font.map(|_| Font::Serif)) {
		let _ = write!(out, r#" fo:font-family="'{}'""#, family(font));
	}
	for (on, off, name, yes, no) in [
		(adds.bold, lacks.bold, "fo:font-weight", "bold", "normal"),
		(
			adds.italic,
			lacks.italic,
			"fo:font-style",
			"italic",
			"normal",
		),
		(
			adds.small_caps,
			lacks.small_caps,
			"fo:font-variant",
			"small-caps",
			"normal",
		),
		(
			adds.strike,
			lacks.strike,
			"style:text-line-through-style",
			"solid",
			"none",
		),
		(
			adds.underline,
			lacks.underline,
			"style:text-underline-style",
			"solid",
			"none",
		),
	] {
		if on || off {
			let _ = write!(out, r#" {name}="{}""#, if on { yes } else { no });
		}
	}
	out.push_str("/>");
	out
}

// spec: DOC#formatted-forms
fn styles(manuscript: &Manuscript) -> String {
	let serif = family(Font::Serif);
	let mut out = format!(
		r#"{DECLARATION}<office:document-styles {NAMESPACES}><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-family="'{serif}'" fo:font-size="11.5pt"/></style:default-style>"#
	);
	let apart = if manuscript.indent {
		r#"fo:text-indent="0.7cm""#
	} else {
		r#"fo:margin-bottom="0.35cm""#
	};
	let border = match manuscript.scene_break {
		SceneBreak::Line => {
			r##" fo:margin-left="5.5cm" fo:margin-right="5.5cm" fo:border-bottom="0.5pt solid #aaaaaa""##
		}
		_ => "",
	};
	let _ = write!(
		out,
		r#"<style:style style:name="Standard" style:family="paragraph" style:class="text"><style:paragraph-properties fo:line-height="135%" {apart}/></style:style>"#
	);
	for (id, name, attributes, paragraph, text) in [
		(
			"First_20_paragraph",
			"First paragraph",
			"",
			r#"fo:text-indent="0cm""#.to_owned(),
			"",
		),
		(
			"Heading_20_1",
			"Heading 1",
			r#" style:default-outline-level="1""#,
			r#"fo:text-indent="0cm" fo:margin-top="0.8cm" fo:margin-bottom="0.4cm" fo:keep-with-next="always""#.to_owned(),
			r#"<style:text-properties fo:font-size="18pt"/>"#,
		),
		(
			"Heading_20_2",
			"Heading 2",
			r#" style:default-outline-level="2""#,
			r#"fo:text-indent="0cm" fo:margin-top="0.55cm" fo:margin-bottom="0.3cm" fo:keep-with-next="always""#.to_owned(),
			r#"<style:text-properties fo:font-size="14pt"/>"#,
		),
		(
			"Scene_20_break",
			"Scene break",
			"",
			format!(r#"fo:text-indent="0cm" fo:margin-top="0.4cm" fo:margin-bottom="0.6cm" fo:text-align="center"{border}"#),
			"",
		),
	] {
		let _ = write!(
			out,
			r#"<style:style style:name="{id}" style:display-name="{name}" style:family="paragraph" style:parent-style-name="Standard" style:next-style-name="Standard"{attributes}><style:paragraph-properties {paragraph}/>{text}</style:style>"#
		);
	}
	let names = names(&[], manuscript.styles.iter().map(|n| n.name.as_str()));
	for (i, (named, name)) in manuscript.styles.iter().zip(names).enumerate() {
		let _ = write!(
			out,
			r#"<style:style style:name="Named{i}" style:display-name="{}" style:family="text">{}</style:style>"#,
			escaped(&name),
			look((named.look, Look::default())),
		);
	}
	out.push_str("</office:styles></office:document-styles>");
	out
}

fn content(manuscript: &Manuscript) -> String {
	let mut body = String::new();
	let mut own: BTreeMap<Difference, usize> = BTreeMap::new();
	for (block, unindented) in manuscript.blocks() {
		let (tag, style, runs): (_, _, &[Run]) = match block {
			Block::Text(runs) if unindented && manuscript.indent => {
				("p", "First_20_paragraph", runs)
			}
			Block::Text(runs) => ("p", "Standard", runs),
			Block::Chapter(runs) => ("h", "Heading_20_1", runs),
			Block::Section(runs) => ("h", "Heading_20_2", runs),
			Block::SceneBreak => ("p", "Scene_20_break", &[]),
		};
		let level = match block {
			Block::Chapter(_) => r#" text:outline-level="1""#,
			Block::Section(_) => r#" text:outline-level="2""#,
			_ => "",
		};
		let _ = write!(body, r#"<text:{tag} text:style-name="{style}"{level}>"#);
		if *block == Block::SceneBreak {
			match manuscript.scene_break {
				SceneBreak::Asterism => body.push('\u{2042}'),
				SceneBreak::Stars => body.push_str("*\u{2003}*\u{2003}*"),
				SceneBreak::Line | SceneBreak::Space => {}
			}
		}
		// Space is only kept as it is after something else.
		let mut spaced = true;
		for run in runs {
			let base = manuscript.base(run);
			let difference = (run.look.beyond(base), run.look.lacks(base));
			let mut spans = 0;
			if let Some(n) = run.named {
				let _ = write!(body, r#"<text:span text:style-name="Named{n}">"#);
				spans += 1;
			}
			if difference != Difference::default() {
				let next = own.len();
				let n = own.entry(difference).or_insert(next);
				let _ = write!(body, r#"<text:span text:style-name="T{n}">"#);
				spans += 1;
			}
			for (i, line) in lines(run).enumerate() {
				if i > 0 {
					body.push_str("<text:line-break/>");
					spaced = true;
				}
				text(line, &mut spaced, &mut body);
			}
			body.push_str(&"</text:span>".repeat(spans));
		}
		let _ = write!(body, "</text:{tag}>");
	}
	let mut out =
		format!("{DECLARATION}<office:document-content {NAMESPACES}><office:automatic-styles>");
	for (difference, n) in own {
		let _ = write!(
			out,
			r#"<style:style style:name="T{n}" style:family="text">{}</style:style>"#,
			look(difference)
		);
	}
	let _ = write!(
		out,
		"</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
	);
	out
}

fn text(line: &str, spaced: &mut bool, out: &mut String) {
	let mut plain = String::new();
	for c in line.chars() {
		let instead = match c {
			' ' if *spaced => Some("<text:s/>"),
			'\t' => Some("<text:tab/>"),
			_ => None,
		};
		if let Some(instead) = instead {
			out.push_str(&escaped(&plain));
			plain.clear();
			out.push_str(instead);
		} else {
			plain.push(c);
		}
		*spaced = c == ' ';
	}
	out.push_str(&escaped(&plain));
}
