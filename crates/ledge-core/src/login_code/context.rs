//! Decides from the words around a number whether it is a login code.

use super::candidate::{Candidate, Shape};
use super::token::{Token, is_anchor};
use super::vocabulary::{OTHER_NUMBERS, UNITS};

/// How many words may separate the announcement from a code after it, by shape.
const REACH_DIGITS: usize = 8;
const REACH_MIXED: usize = 3;
const REACH_DATE_LIKE: usize = 2;
/// The same for a code before its explanation: `123456 is your code`.
const REACH_EXPLANATION: usize = 6;
/// How far to look back for words such as `order number`.
const REACH_OTHER_NUMBER: usize = 3;

/// Confidence of each situation; the distance in words is subtracted from the first two.
const ANNOUNCED: usize = 100;
const EXPLAINED: usize = 90;
const ALONE: usize = 50;

pub(super) struct Context<'a> {
    tokens: &'a [Token],
    /// Positions of the words that announce a code. Never empty.
    anchors: Vec<usize>,
}

impl<'a> Context<'a> {
    /// `None` when nothing in the text announces a code.
    pub(super) fn new(tokens: &'a [Token]) -> Option<Self> {
        let anchors: Vec<usize> = (0..tokens.len())
            .filter(|index| is_anchor(tokens, *index))
            .collect();
        (!anchors.is_empty()).then_some(Self { tokens, anchors })
    }

    /// Higher is better; `None` when the candidate is something else.
    pub(super) fn confidence(&self, candidate: &Candidate) -> Option<usize> {
        if self.is_part_of_longer_number(candidate)
            || self.is_quantity(candidate)
            || self.belongs_to_other_number(candidate)
        {
            return None;
        }
        self.announced(candidate)
            .or_else(|| self.explained(candidate))
            .or_else(|| self.alone(candidate))
    }

    /// The words before and after the candidate on its line.
    fn neighbours(&self, candidate: &Candidate) -> (Option<&Token>, Option<&Token>) {
        let line = self.tokens[candidate.first].line;
        let on_line = |token: &&Token| token.line == line;
        let before = candidate.first.checked_sub(1).map(|at| &self.tokens[at]);
        let after = self.tokens.get(candidate.last + 1);
        (before.filter(on_line), after.filter(on_line))
    }

    /// More digits around it: a phone or card number.
    fn is_part_of_longer_number(&self, candidate: &Candidate) -> bool {
        let starts_with_digit = |token: &Token| {
            let number = token.core.trim_start_matches('+');
            number.starts_with(|c: char| c.is_ascii_digit())
        };
        let (before, after) = self.neighbours(candidate);
        before.is_some_and(starts_with_digit) || after.is_some_and(starts_with_digit)
    }

    fn is_quantity(&self, candidate: &Candidate) -> bool {
        let (_, after) = self.neighbours(candidate);
        after.is_some_and(|token| token.is_one_of(UNITS))
    }

    /// `order number 123456`: looks a few words back, until the word that announces a code.
    fn belongs_to_other_number(&self, candidate: &Candidate) -> bool {
        let line = self.tokens[candidate.first].line;
        (0..candidate.first)
            .rev()
            .take(REACH_OTHER_NUMBER)
            .take_while(|index| {
                let token = &self.tokens[*index];
                token.line == line && !token.ends_sentence && !self.anchors.contains(index)
            })
            .any(|index| self.tokens[index].is_one_of(OTHER_NUMBERS))
    }

    fn are_in_one_sentence(&self, from: usize, to: usize) -> bool {
        self.tokens[from].line == self.tokens[to].line
            && !self.tokens[from..to]
                .iter()
                .any(|token| token.ends_sentence)
    }

    /// `Your code is 123456`
    fn announced(&self, candidate: &Candidate) -> Option<usize> {
        let reach = match candidate.shape {
            Shape::Digits => REACH_DIGITS,
            Shape::Mixed => REACH_MIXED,
            Shape::DateLike => REACH_DATE_LIKE,
        };
        let anchor = *self.anchors.iter().rfind(|at| **at < candidate.first)?;
        let distance = candidate.first - anchor;
        let is_near = distance <= reach && self.are_in_one_sentence(anchor, candidate.first);
        is_near.then_some(ANNOUNCED - distance.min(REACH_DIGITS))
    }

    /// `123456 is your code`
    fn explained(&self, candidate: &Candidate) -> Option<usize> {
        let anchor = *self.anchors.iter().find(|at| **at > candidate.last)?;
        let distance = anchor - candidate.last;
        let is_near = candidate.shape == Shape::Digits
            && distance <= REACH_EXPLANATION
            && self.are_in_one_sentence(candidate.last, anchor);
        is_near.then_some(EXPLAINED - distance.min(REACH_EXPLANATION))
    }

    /// The code is a line or a sentence of its own.
    fn alone(&self, candidate: &Candidate) -> Option<usize> {
        let (before, after) = self.neighbours(candidate);
        let is_alone = before.is_none_or(|token| token.ends_sentence)
            && (after.is_none() || self.tokens[candidate.last].ends_sentence);
        (is_alone && candidate.shape != Shape::DateLike).then_some(ALONE)
    }
}
