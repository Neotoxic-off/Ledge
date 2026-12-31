//! One name, and how well it matches a query.

use super::{Category, Query, UseCount};
use crate::text::fold_char;

/// Longer names are cut for the search.
const MAX_NAME: usize = 512;

/// Higher is better. The kinds of match are far enough apart for habits to change the order only between neighbours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Score(i32);

const EXACT: i32 = 1200;
const PREFIX: i32 = 1000;
const WORD_PREFIX: i32 = 880;
const EVERY_WORD: i32 = 820;
const INITIALS: i32 = 780;
const INSIDE: i32 = 640;
const FUZZY: i32 = 300;
const MAX_FUZZY: i32 = 600;
const FUZZY_WORD_START: i32 = 25;
const FUZZY_CONSECUTIVE: i32 = 15;
const MAX_LENGTH_PENALTY: usize = 60;
/// Each doubling of the number of uses is worth the same.
const USE_DOUBLING: i32 = 20;
const MAX_USE_DOUBLINGS: u32 = 8;

pub(super) struct Candidate {
    /// Lower case, without accents.
    name: Box<str>,
    /// Byte offsets in `name` where a word starts, camel case included.
    word_starts: Box<[u16]>,
    category: Category,
    uses: UseCount,
}

impl Candidate {
    pub(super) fn new(name: &str, category: Category, uses: UseCount) -> Self {
        let mut folded = String::with_capacity(name.len());
        let mut word_starts = Vec::new();
        let mut previous = ' ';
        for c in name.chars().take(MAX_NAME) {
            if starts_word(previous, c)
                && let Ok(offset) = u16::try_from(folded.len())
            {
                word_starts.push(offset);
            }
            fold_char(c, &mut folded);
            previous = c;
        }
        Self {
            name: folded.into(),
            word_starts: word_starts.into(),
            category,
            uses,
        }
    }

    pub(super) const fn record_use(&mut self) {
        self.uses.0 = self.uses.0.saturating_add(1);
    }

    pub(super) fn score(&self, query: &Query) -> Option<Score> {
        let quality = self.quality(query)?;
        let extra_length = self.name.len().saturating_sub(query.text.len());
        let penalty = i32::try_from(extra_length.min(MAX_LENGTH_PENALTY)).unwrap_or_default();
        Some(Score(
            quality - penalty + self.habit() + self.category_bonus(),
        ))
    }

    fn habit(&self) -> i32 {
        let doublings = self.uses.0.saturating_add(1).ilog2().min(MAX_USE_DOUBLINGS);
        i32::try_from(doublings).unwrap_or_default() * USE_DOUBLING
    }

    const fn category_bonus(&self) -> i32 {
        match self.category {
            Category::App => 50,
            Category::Setting => 25,
            Category::File => 0,
        }
    }

    fn quality(&self, query: &Query) -> Option<i32> {
        let text = query.text;
        if *self.name == *text {
            Some(EXACT)
        } else if self.name.starts_with(text) {
            Some(PREFIX)
        } else if self.has_word_starting_with(text) {
            Some(WORD_PREFIX)
        } else if query.words.len() > 1 && self.has_every_word(query.words) {
            Some(EVERY_WORD)
        } else if text.len() > 1 && self.initials_start_with(text) {
            Some(INITIALS)
        } else if self.name.contains(text) {
            Some(INSIDE)
        } else {
            self.fuzzy(query.words)
        }
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        self.word_starts
            .iter()
            .filter_map(|start| self.name.get(usize::from(*start)..))
    }

    fn has_word_starting_with(&self, text: &str) -> bool {
        self.words().any(|word| word.starts_with(text))
    }

    fn has_every_word(&self, words: &[&str]) -> bool {
        words.iter().all(|word| self.has_word_starting_with(word))
    }

    fn initials_start_with(&self, text: &str) -> bool {
        let mut initials = self.words().filter_map(|word| word.chars().next());
        text.chars().all(|c| initials.next() == Some(c))
    }

    fn is_word_start(&self, offset: usize) -> bool {
        u16::try_from(offset).is_ok_and(|offset| self.word_starts.binary_search(&offset).is_ok())
    }

    /// Letters of the query in order, with holes: better when they follow each other or start words.
    fn fuzzy(&self, words: &[&str]) -> Option<i32> {
        let mut letters = words.iter().flat_map(|word| word.chars());
        let mut wanted = letters.next()?;
        let mut score = FUZZY;
        let first = self.name.find(wanted)?;
        let mut follows_match = false;
        for (offset, c) in self.name[first..].char_indices() {
            if c != wanted {
                score -= 1;
                follows_match = false;
                continue;
            }
            score += i32::from(self.is_word_start(first + offset)) * FUZZY_WORD_START;
            score += i32::from(follows_match) * FUZZY_CONSECUTIVE;
            follows_match = true;
            match letters.next() {
                Some(next) => wanted = next,
                None => return Some(score.clamp(1, MAX_FUZZY)),
            }
        }
        None
    }
}

fn starts_word(previous: char, c: char) -> bool {
    let is_camel_case = previous.is_lowercase() && c.is_uppercase();
    let is_number = previous.is_alphabetic() && c.is_numeric();
    c.is_alphanumeric() && (!previous.is_alphanumeric() || is_camel_case || is_number)
}
