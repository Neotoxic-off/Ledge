//! Turns untrusted text into text that is safe to show.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Cap for names, subjects and other one-line text.
const MAX_LINE_CHARS: usize = 512;
/// Cap for mails, release notes and whole lyrics.
const MAX_BODY_CHARS: usize = 200_000;

/// Text from outside, capped and without control or bidirectional characters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String")]
pub struct PlainText(String);

impl PlainText {
    /// One trimmed line: line breaks and tabs become spaces.
    #[must_use]
    pub fn line(input: &str) -> Self {
        let spaced = input.chars().map(|character| {
            if is_line_break(character) || character == '\t' {
                ' '
            } else {
                character
            }
        });
        let visible = spaced.filter(|character| !is_hidden(*character));
        Self::collect(visible, MAX_LINE_CHARS)
    }

    /// Trimmed text that keeps its line breaks and tabs.
    #[must_use]
    pub fn body(input: &str) -> Self {
        let broken = input.chars().map(|character| {
            if is_line_break(character) {
                '\n'
            } else {
                character
            }
        });
        let visible =
            broken.filter(|character| matches!(character, '\n' | '\t') || !is_hidden(*character));
        Self::collect(visible, MAX_BODY_CHARS)
    }

    fn collect(characters: impl Iterator<Item = char>, max_chars: usize) -> Self {
        let text: String = characters.take(max_chars).collect();
        Self(text.trim().to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Deserialized text may come from another program, so it is cleaned like the rest.
impl From<String> for PlainText {
    fn from(input: String) -> Self {
        Self::line(&input)
    }
}

impl fmt::Display for PlainText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_line_break(character: char) -> bool {
    matches!(character, '\n' | '\u{2028}' | '\u{2029}')
}

fn is_hidden(character: char) -> bool {
    character.is_control() || is_bidi_control(character)
}

fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
mod tests {
    use super::{MAX_LINE_CHARS, PlainText};

    #[test]
    fn line_removes_control_and_bidi_characters() {
        let cleaned = PlainText::line(" a\r\nb\u{202E}c\u{7}\td\u{2028}e ");
        assert_eq!(cleaned.as_str(), "a bc d e");
    }

    #[test]
    fn line_is_capped() {
        let long = "é".repeat(MAX_LINE_CHARS + 1);
        let kept = PlainText::line(&long).as_str().chars().count();
        assert_eq!(kept, MAX_LINE_CHARS);
    }

    #[test]
    fn body_keeps_line_breaks() {
        assert_eq!(PlainText::body("a\r\n\tb\u{2066}\0\n").as_str(), "a\n\tb");
    }
}
