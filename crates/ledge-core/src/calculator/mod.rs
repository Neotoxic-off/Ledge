//! Calculator: expressions, tidy numbers and the tape.

mod number;
mod parser;
mod tape;
#[cfg(test)]
mod tests;

use thiserror::Error;

pub use number::Number;
pub use tape::{Tape, TapeEntry};

use parser::Parser;

/// Longest accepted expression, in characters.
pub const MAX_LENGTH: usize = 256;
const OPERATORS: &str = "+-−*×/÷^%";

/// Why a calculation has no result. The message can be shown as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CalcError {
    #[error("Type a calculation")]
    Empty,
    #[error("This calculation is too long")]
    TooLong,
    #[error("Too many nested parentheses")]
    TooDeep,
    #[error("Unexpected “{0}”")]
    Unexpected(char),
    #[error("The calculation is not finished")]
    Unfinished,
    #[error("A parenthesis is not closed")]
    Unclosed,
    #[error("This number is not valid")]
    BadNumber,
    #[error("Write a percentage before “of”, like 15% of 249")]
    OfNeedsPercent,
    #[error("Cannot divide by zero")]
    DivisionByZero,
    #[error("The result is too large")]
    TooLarge,
    #[error("This has no real result")]
    Undefined,
    #[error("There is no previous result")]
    NoPrevious,
}

/// Computes an expression such as `(2 + 3) * 4^2`, `15% of 249` or `249 + 15%`.
///
/// # Errors
/// A [`CalcError`] that says what is wrong.
pub fn evaluate(input: &str) -> Result<Number, CalcError> {
    evaluate_after(input, None)
}

/// Same as [`evaluate`], where `ans` stands for the previous result.
fn evaluate_after(input: &str, previous: Option<Number>) -> Result<Number, CalcError> {
    if input.chars().count() > MAX_LENGTH {
        return Err(CalcError::TooLong);
    }
    if input.trim().is_empty() {
        return Err(CalcError::Empty);
    }
    Parser::new(input, previous).parse().map(Number::new)
}

/// The result to offer in the search field, only when the text really is a calculation.
#[must_use]
pub fn evaluate_query(input: &str) -> Option<Number> {
    let query = input.trim();
    let has_operator = query
        .char_indices()
        .any(|(at, c)| at > 0 && OPERATORS.contains(c));
    let is_plain_number = query.parse::<f64>().is_ok();
    if !has_operator || is_plain_number {
        return None;
    }
    evaluate(query).ok()
}
