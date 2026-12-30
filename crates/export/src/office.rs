//! What the office suites' two forms have in common: XML files in a zip archive.

use std::{
	collections::BTreeSet,
	io::{self, Cursor, Write as _},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{Font, Look};

pub mod docx;
pub mod odt;

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn archive(files: &[(&str, String)]) -> io::Result<Vec<u8>> {
	let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
	for (name, contents) in files {
		// OpenDocument has the type of the file readable without decompressing anything.
		let method = match *name {
			"mimetype" => CompressionMethod::Stored,
			_ => CompressionMethod::Deflated,
		};
		let options = SimpleFileOptions::default().compression_method(method);
		zip.start_file(*name, options)?;
		zip.write_all(contents.as_bytes())?;
	}
	Ok(zip.finish()?.into_inner())
}

/// Text as it's written in XML, in contents and attributes both.
fn escaped(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			// Not allowed in XML in any way.
			'\u{fffe}' | '\u{ffff}' => {}
			c if c.is_control() && c != '\t' => {}
			_ => out.push(c),
		}
	}
	out
}

fn family(font: Font) -> &'static str {
	match font {
		Font::Serif => "Georgia",
		Font::Sans => "Arial",
		Font::Mono => "Courier New",
		Font::Hand => "Segoe Print",
	}
}

/// Names for the author's styles that no two share, nor the program's own, whatever the case.
fn names<'a>(own: &[&str], styles: impl Iterator<Item = &'a str>) -> Vec<String> {
	let mut taken: BTreeSet<String> = own.iter().map(|name| name.to_lowercase()).collect();
	let mut names = Vec::new();
	for style in styles {
		let mut name = style.to_owned();
		while !taken.insert(name.to_lowercase()) {
			name.push_str(" (style)");
		}
		names.push(name);
	}
	names
}

/// How text differs from its named style: what it adds, and what it leaves out.
type Difference = (Look, Look);
