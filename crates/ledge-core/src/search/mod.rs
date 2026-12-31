//! Ranking of apps, files and settings for a typed query.

mod candidate;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;

use crate::text::fold;
use candidate::{Candidate, Score};

const MAX_QUERY: usize = 128;

/// What a candidate is. With equal names, apps come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    App,
    Setting,
    File,
}

/// How often the user opened something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct UseCount(pub u32);

/// Position of a candidate in the order of the calls to [`SearchIndex::push`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CandidateId(pub usize);

/// A typed query, prepared for the comparison.
struct Query<'a> {
    text: &'a str,
    words: &'a [&'a str],
}

/// Names prepared once, then searched at every key press.
#[derive(Default)]
pub struct SearchIndex {
    candidates: Vec<Candidate>,
}

impl SearchIndex {
    pub fn push(&mut self, name: &str, category: Category, uses: UseCount) -> CandidateId {
        self.candidates.push(Candidate::new(name, category, uses));
        CandidateId(self.candidates.len() - 1)
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.candidates.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// Counts one more use of a candidate. An unknown one is ignored.
    pub fn record_use(&mut self, id: CandidateId) {
        if let Some(candidate) = self.candidates.get_mut(id.0) {
            candidate.record_use();
        }
    }

    /// The best `limit` candidates, best first. An empty query matches nothing.
    #[must_use]
    pub fn search(&self, typed: &str, limit: usize) -> Vec<CandidateId> {
        let bounded: String = typed.chars().take(MAX_QUERY).collect();
        let folded = fold(&bounded);
        let words: Vec<&str> = folded.split_whitespace().collect();
        let text = words.join(" ");
        if text.is_empty() {
            return Vec::new();
        }
        let query = Query {
            text: &text,
            words: &words,
        };
        let mut matches: Vec<(Reverse<Score>, CandidateId)> = self
            .candidates
            .iter()
            .enumerate()
            .filter_map(|(index, candidate)| {
                let score = candidate.score(&query)?;
                Some((Reverse(score), CandidateId(index)))
            })
            .collect();
        // Sorting only what is shown keeps every key press fast.
        if matches.len() > limit {
            matches.select_nth_unstable(limit);
            matches.truncate(limit);
        }
        matches.sort_unstable();
        matches.into_iter().map(|(_, id)| id).collect()
    }
}
