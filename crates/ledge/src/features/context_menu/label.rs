//! The text of an entry, as its program wrote it.

use ledge_core::text::{CharLimit, sanitize};

const LONGEST: CharLimit = CharLimit(120);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Label {
    pub text: String,
    /// The key that chooses the entry, in upper case.
    pub access_key: Option<char>,
    pub shortcut: Option<String>,
}

impl Label {
    /// Reads `Cu&t\tCtrl+X`: the access key follows `&`, the shortcut follows a tab, `&&` is a
    /// real ampersand.
    pub fn parse(raw: &str) -> Self {
        let (name, shortcut) = match raw.split_once('\t') {
            Some((name, shortcut)) => (name, Some(sanitize(shortcut, LONGEST))),
            None => (raw, None),
        };
        let mut text = String::with_capacity(name.len());
        let mut access_key = None;
        let mut characters = name.chars();
        while let Some(character) = characters.next() {
            if character != '&' {
                text.push(character);
                continue;
            }
            let Some(next) = characters.next() else {
                break;
            };
            text.push(next);
            if next != '&' {
                access_key = next.to_uppercase().next();
            }
        }
        Self {
            text: sanitize(&text, LONGEST),
            access_key,
            shortcut: shortcut.filter(|shortcut| !shortcut.is_empty()),
        }
    }

    /// Whether this key chooses the entry: its access key, or its first letter without one.
    pub fn answers_to(&self, key: char) -> bool {
        self.access_key
            .or_else(|| self.text.chars().next()?.to_uppercase().next())
            == Some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_split_into_text_key_and_shortcut() {
        let cases = [
            ("Cu&t\tCtrl+X", "Cut", Some('T'), Some("Ctrl+X")),
            ("Save && &close", "Save & close", Some('C'), None),
            ("Plain", "Plain", None, None),
            ("End&", "End", None, None),
            ("&\u{e9}diter", "\u{e9}diter", Some('\u{c9}'), None),
            ("Evil\u{202e}txt", "Eviltxt", None, None),
            ("", "", None, None),
        ];
        for (raw, text, access_key, shortcut) in cases {
            let expected = Label {
                text: text.to_owned(),
                access_key,
                shortcut: shortcut.map(str::to_owned),
            };
            assert_eq!(Label::parse(raw), expected, "{raw}");
        }
    }

    #[test]
    fn the_first_letter_replaces_a_missing_access_key() {
        assert!(Label::parse("open").answers_to('O'));
        assert!(Label::parse("Cu&t").answers_to('T'));
        assert!(!Label::parse("Cu&t").answers_to('C'));
        assert!(!Label::parse("").answers_to('A'));
    }
}
