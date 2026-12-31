//! The words of a message, with their place in it.

use super::vocabulary::{ANCHORS, OTHER_CODES};
use crate::text::fold;

const PUNCTUATION: &str = ".,:;!?\"'()[]<>*«»“”‘’`|";

pub(super) struct Token {
    /// Without the punctuation around it.
    pub(super) core: String,
    /// In lower case, without accents.
    pub(super) plain: String,
    pub(super) line: usize,
    pub(super) ends_sentence: bool,
}

impl Token {
    fn new(word: &str, line: usize) -> Self {
        let core = word.trim_matches(|c| PUNCTUATION.contains(c));
        Self {
            core: core.to_owned(),
            plain: fold(core),
            line,
            ends_sentence: word.ends_with(['.', '!', '?']),
        }
    }

    pub(super) fn is_one_of(&self, words: &[&str]) -> bool {
        words.contains(&self.plain.as_str())
    }
}

pub(super) fn tokens(text: &str) -> Vec<Token> {
    text.lines()
        .enumerate()
        .flat_map(|(line, content)| {
            content
                .split_whitespace()
                .flat_map(split_label)
                .map(move |word| Token::new(word, line))
        })
        .collect()
}

/// `code:123456` is two words.
fn split_label(word: &str) -> Vec<&str> {
    match word.split_once([':', '=']) {
        Some((label, value))
            if label.chars().all(char::is_alphabetic)
                && value.starts_with(char::is_alphanumeric) =>
        {
            vec![label, value]
        }
        _ => vec![word],
    }
}

/// True when the word at `index` announces a login code, and not a promotion or postal code.
pub(super) fn is_anchor(tokens: &[Token], index: usize) -> bool {
    let token = &tokens[index];
    let names_other_code = |other: &Token| other.line == token.line && other.is_one_of(OTHER_CODES);
    let before = index.checked_sub(1).and_then(|before| tokens.get(before));
    let after = tokens.get(index + 1);
    token.is_one_of(ANCHORS)
        && !before.is_some_and(names_other_code)
        && !after.is_some_and(names_other_code)
}
