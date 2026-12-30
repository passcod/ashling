use std::{fmt::Write as _, io};

use super::{DECLARATION, Difference, archive, escaped, family, names};
use crate::{Block, Font, Look, Manuscript, Run, SceneBreak, lines};

const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

pub fn write(manuscript: &Manuscript) -> io::Result<Vec<u8>> {
	archive(&[
		("[Content_Types].xml", types()),
		("_rels/.rels", relations()),
		("docProps/core.xml", properties(manuscript)),
		("word/_rels/document.xml.rels", document_relations()),
		("word/styles.xml", styles(manuscript)),
		("word/document.xml", document(manuscript)),
	])
}

fn types() -> String {
	format!(
		r#"{DECLARATION}<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{TYPE}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{TYPE}.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
	)
}

fn relations() -> String {
	format!(
		r#"{DECLARATION}<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{RELATIONS}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="{PACKAGE}/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
	)
}

fn document_relations() -> String {
	format!(
		r#"{DECLARATION}<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{RELATIONS}/styles" Target="styles.xml"/></Relationships>"#
	)
}

fn properties(manuscript: &Manuscript) -> String {
	let title = escaped(&manuscript.title);
	format!(
		r#"{DECLARATION}<cp:coreProperties xmlns:cp="{PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title></cp:coreProperties>"#
	)
}

/// What a run or a style says of its look, in the order the form asks for.
fn look((adds, lacks): Difference) -> String {
	let mut out = String::new();
	if let Some(font) = adds.font.or(lacks.font.map(|_| Font::Serif)) {
		let font = family(font);
		let _ = write!(
			out,
			r#"<w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/>"#
		);
	}
	for (name, on, off) in [
		("b", adds.bold, lacks.bold),
		("i", adds.italic, lacks.italic),
		("smallCaps", adds.small_caps, lacks.small_caps),
		("strike", adds.strike, lacks.strike),
	] {
		if on {
			let _ = write!(out, "<w:{name}/>");
		} else if off {
			let _ = write!(out, r#"<w:{name} w:val="0"/>"#);
		}
	}
	if adds.underline {
		out.push_str(r#"<w:u w:val="single"/>"#);
	} else if lacks.underline {
		out.push_str(r#"<w:u w:val="none"/>"#);
	}
	out
}

// spec: DOC#formatted-forms
fn styles(manuscript: &Manuscript) -> String {
	let serif = family(Font::Serif);
	let mut out = format!(
		r#"{DECLARATION}<w:styles xmlns:w="{MAIN}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{serif}" w:hAnsi="{serif}" w:cs="{serif}"/><w:sz w:val="23"/></w:rPr></w:rPrDefault></w:docDefaults>"#
	);
	let (spacing, indent) = if manuscript.indent {
		("", r#"<w:ind w:firstLine="400"/>"#)
	} else {
		(r#" w:after="200""#, "")
	};
	let _ = write!(
		out,
		r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:spacing{spacing} w:line="320" w:lineRule="auto"/>{indent}</w:pPr></w:style>"#
	);
	let border = match manuscript.scene_break {
		SceneBreak::Line => {
			r#"<w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="AAAAAA"/></w:pBdr>"#
		}
		_ => "",
	};
	let sides = match manuscript.scene_break {
		SceneBreak::Line => 3000,
		_ => 0,
	};
	for (id, name, paragraph, run) in [
		(
			"FirstParagraph",
			"First Paragraph",
			r#"<w:ind w:firstLine="0"/>"#.to_owned(),
			"",
		),
		(
			"Heading1",
			"heading 1",
			r#"<w:keepNext/><w:spacing w:before="480" w:after="240"/><w:ind w:firstLine="0"/><w:outlineLvl w:val="0"/>"#.to_owned(),
			r#"<w:sz w:val="36"/>"#,
		),
		(
			"Heading2",
			"heading 2",
			r#"<w:keepNext/><w:spacing w:before="320" w:after="160"/><w:ind w:firstLine="0"/><w:outlineLvl w:val="1"/>"#.to_owned(),
			r#"<w:sz w:val="28"/>"#,
		),
		(
			"SceneBreak",
			"Scene Break",
			format!(r#"{border}<w:spacing w:before="240" w:after="360"/><w:ind w:left="{sides}" w:right="{sides}" w:firstLine="0"/><w:jc w:val="center"/>"#),
			"",
		),
	] {
		let _ = write!(
			out,
			r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#
		);
	}
	// Word takes a comma as the start of another name for the same style.
	let given: Vec<String> = manuscript
		.styles
		.iter()
		.map(|n| n.name.replace(',', " "))
		.collect();
	let own = [
		"Normal",
		"First Paragraph",
		"heading 1",
		"heading 2",
		"Scene Break",
	];
	let names = names(&own, given.iter().map(String::as_str));
	for (i, (named, name)) in manuscript.styles.iter().zip(names).enumerate() {
		let _ = write!(
			out,
			r#"<w:style w:type="character" w:customStyle="1" w:styleId="Named{i}"><w:name w:val="{}"/><w:qFormat/><w:rPr>{}</w:rPr></w:style>"#,
			escaped(&name),
			look((named.look, Look::default())),
		);
	}
	out.push_str("</w:styles>");
	out
}

fn document(manuscript: &Manuscript) -> String {
	let mut out = format!(r#"{DECLARATION}<w:document xmlns:w="{MAIN}"><w:body>"#);
	for (block, unindented) in manuscript.blocks() {
		let (style, runs): (_, &[Run]) = match block {
			Block::Text(runs) if unindented && manuscript.indent => ("FirstParagraph", runs),
			Block::Text(runs) => ("Normal", runs),
			Block::Chapter(runs) => ("Heading1", runs),
			Block::Section(runs) => ("Heading2", runs),
			Block::SceneBreak => ("SceneBreak", &[]),
		};
		let _ = write!(out, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#);
		if *block == Block::SceneBreak {
			match manuscript.scene_break {
				SceneBreak::Asterism => out.push_str("<w:r><w:t>\u{2042}</w:t></w:r>"),
				SceneBreak::Stars => {
					out.push_str("<w:r><w:t>*\u{2003}*\u{2003}*</w:t></w:r>");
				}
				SceneBreak::Line | SceneBreak::Space => {}
			}
		}
		for run in runs {
			let base = manuscript.base(run);
			out.push_str("<w:r><w:rPr>");
			if let Some(n) = run.named {
				let _ = write!(out, r#"<w:rStyle w:val="Named{n}"/>"#);
			}
			out.push_str(&look((run.look.beyond(base), run.look.lacks(base))));
			out.push_str("</w:rPr>");
			for (i, line) in lines(run).enumerate() {
				if i > 0 {
					out.push_str("<w:br/>");
				}
				for (i, part) in line.split('\t').enumerate() {
					if i > 0 {
						out.push_str("<w:tab/>");
					}
					if !part.is_empty() {
						let part = escaped(part);
						let _ = write!(out, r#"<w:t xml:space="preserve">{part}</w:t>"#);
					}
				}
			}
			out.push_str("</w:r>");
		}
		out.push_str("</w:p>");
	}
	out.push_str("<w:sectPr/></w:body></w:document>");
	out
}
