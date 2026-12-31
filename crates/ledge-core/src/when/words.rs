//! The typed words, without case, accents or punctuation.

use crate::text::fold;

const PUNCTUATION: [char; 8] = [',', ';', '.', '!', '?', '(', ')', ':'];

/// Same length as `originals`: a word made of punctuation becomes empty.
pub(super) fn plain_words(originals: &[&str]) -> Vec<String> {
    originals
        .iter()
        .map(|word| fold(word).trim_matches(PUNCTUATION).to_owned())
        .collect()
}

/// A view on the words that are left to read. Reading past the end gives an empty word.
#[derive(Clone, Copy)]
pub(super) struct Words<'a>(&'a [String]);

impl<'a> Words<'a> {
    pub(super) const fn new(words: &'a [String]) -> Self {
        Self(words)
    }

    pub(super) fn at(self, index: usize) -> &'a str {
        self.0.get(index).map_or("", String::as_str)
    }

    pub(super) fn skip(self, count: usize) -> Self {
        Self(self.0.get(count..).unwrap_or_default())
    }

    pub(super) const fn len(self) -> usize {
        self.0.len()
    }

    pub(super) const fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    /// The first `count` words, for an error message.
    pub(super) fn first(self, count: usize) -> String {
        self.0.get(..count).unwrap_or(self.0).join(" ")
    }
}
