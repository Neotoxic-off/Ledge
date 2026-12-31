//! Words that have the shape of a login code.

use std::ops::RangeInclusive;

use super::token::Token;
use super::vocabulary::PROMOTION;

const DIGITS: RangeInclusive<usize> = 4..=8;
const MIXED: RangeInclusive<usize> = 5..=8;
const HALF: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Digits,
    /// A year, or a date such as 20270114, unless the text says otherwise.
    DateLike,
    /// Digits and capital letters.
    Mixed,
}

pub(super) struct Candidate {
    pub(super) code: String,
    pub(super) shape: Shape,
    /// Positions of its first and last words.
    pub(super) first: usize,
    pub(super) last: usize,
}

impl Candidate {
    pub(super) fn at(tokens: &[Token], index: usize) -> Option<Self> {
        let core = tokens[index].core.as_str();
        let found = |code: String, shape| Self {
            code,
            shape,
            first: index,
            last: index,
        };
        if let Some(code) = two_halves(tokens, index) {
            return Some(Self {
                last: index + 1,
                ..found(code, Shape::Digits)
            });
        }
        if is_digits(core) {
            return DIGITS
                .contains(&core.len())
                .then(|| found(core.to_owned(), digits_shape(core)));
        }
        if let Some((left, right)) = core.split_once('-') {
            return hyphenated(left, right).map(|code| found(code, Shape::Digits));
        }
        let may_be_promotion = || tokens.iter().any(|token| token.is_one_of(PROMOTION));
        (is_mixed(core) && !may_be_promotion()).then(|| found(core.to_owned(), Shape::Mixed))
    }
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_mixed(text: &str) -> bool {
    MIXED.contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        && text.bytes().any(|b| b.is_ascii_digit())
}

fn digits_shape(digits: &str) -> Shape {
    let has_date_length = matches!(digits.len(), 4 | 8);
    if has_date_length && (digits.starts_with("19") || digits.starts_with("20")) {
        Shape::DateLike
    } else {
        Shape::Digits
    }
}

/// `123 456`
fn two_halves(tokens: &[Token], index: usize) -> Option<String> {
    let (left, right) = (&tokens[index], tokens.get(index + 1)?);
    let is_half = |token: &Token| token.core.len() == HALF && is_digits(&token.core);
    let is_code = is_half(left) && is_half(right) && left.line == right.line && !left.ends_sentence;
    is_code.then(|| format!("{}{}", left.core, right.core))
}

/// `123-456`, or `G-123456` where the letter is not part of what has to be typed.
fn hyphenated(left: &str, right: &str) -> Option<String> {
    let are_halves = left.len() == right.len()
        && matches!(left.len(), 3 | 4)
        && is_digits(left)
        && is_digits(right);
    if are_halves {
        return Some(format!("{left}{right}"));
    }
    let has_letter = left.len() == 1 && left.bytes().all(|b| b.is_ascii_uppercase());
    let is_code = has_letter && MIXED.contains(&right.len()) && is_digits(right);
    is_code.then(|| right.to_owned())
}
