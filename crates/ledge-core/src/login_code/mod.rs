//! Finds a one-time login code in a notification or a mail. When in doubt, it finds nothing.

mod candidate;
mod context;
#[cfg(test)]
mod tests;
mod token;
mod vocabulary;

use std::fmt;

use crate::text::{CharLimit, sanitize_multiline};
use candidate::Candidate;
use context::Context;
use token::tokens;

const MAX_TEXT: CharLimit = CharLimit(4000);

/// A code to copy, without separators. It is secret: `Debug` hides it so that it never reaches a log.
#[derive(Clone, PartialEq, Eq)]
pub struct LoginCode(String);

impl LoginCode {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LoginCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginCode(hidden)")
    }
}

/// The login code of a text, or `None`.
#[must_use]
pub fn extract(text: &str) -> Option<LoginCode> {
    let clean = sanitize_multiline(text, MAX_TEXT);
    let tokens = tokens(&clean);
    let context = Context::new(&tokens)?;
    let mut best: Option<(usize, Candidate)> = None;
    for candidate in (0..tokens.len()).filter_map(|index| Candidate::at(&tokens, index)) {
        let Some(confidence) = context.confidence(&candidate) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(highest, _)| confidence > *highest)
        {
            best = Some((confidence, candidate));
        }
    }
    best.map(|(_, candidate)| LoginCode(candidate.code))
}
