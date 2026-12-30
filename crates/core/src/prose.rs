//! How paragraphs and the lines in them are told apart, and what they are in plain text.

/// Ends a paragraph.
pub const PARAGRAPH: char = '\n';
/// Starts a new line in the same paragraph.
pub const LINE: char = '\u{2028}';

/// A scene break, as the only character of a paragraph.
// spec: FMT#scene-breaks
pub const SCENE_BREAK: char = '\u{2042}';

pub(crate) fn breaks(c: char) -> bool {
	c == PARAGRAPH || c == LINE
}

/// Text as plain text, with an empty line between paragraphs.
// spec: DOC#plain-text
pub fn to_plain(text: &str) -> String {
	let mut plain = String::with_capacity(text.len());
	let mut chars = text.chars().peekable();
	while let Some(c) = chars.next() {
		match c {
			LINE => plain.push('\n'),
			PARAGRAPH => {
				plain.push('\n');
				if chars.peek() != Some(&PARAGRAPH) {
					plain.push('\n');
				}
			}
			_ => plain.push(c),
		}
	}
	plain
}

/// The text that plain text stands for.
// spec: DOC#plain-text
pub fn from_plain(plain: &str) -> String {
	let plain = plain.replace("\r\n", "\n").replace('\r', "\n");
	if !plain.contains("\n\n") {
		return plain;
	}
	let mut text = String::with_capacity(plain.len());
	let mut lines = 0;
	for c in plain.chars().map(Some).chain([None]) {
		if c == Some('\n') {
			lines += 1;
			continue;
		}
		match lines {
			0 => {}
			1 => text.push(LINE),
			_ => text.extend(std::iter::repeat_n(PARAGRAPH, lines - 1)),
		}
		lines = 0;
		text.extend(c);
	}
	text
}

#[cfg(test)]
mod tests {
	use super::*;

	// spec: DOC#plain-text
	#[test]
	fn paragraphs_and_lines_survive_plain_text() {
		for (text, plain) in [
			("One.\nTwo.", "One.\n\nTwo."),
			("One.\nTwo,\u{2028}too.", "One.\n\nTwo,\ntoo."),
			("One.\n\nTwo.", "One.\n\n\nTwo."),
			("One.\n", "One.\n\n"),
			("", ""),
		] {
			assert_eq!(to_plain(text), plain);
			assert_eq!(from_plain(plain), text);
		}
	}

	// spec: DOC#plain-text
	#[test]
	fn without_empty_lines_each_line_is_a_paragraph() {
		assert_eq!(from_plain("One.\r\nTwo.\r\n"), "One.\nTwo.\n");
		assert_eq!(from_plain("One.\r\n\r\nTwo.\r\n"), "One.\nTwo.\u{2028}");
	}
}
