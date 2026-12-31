//! The history of calculations, where each one can continue from the last result.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::{CalcError, Number, evaluate_after};

pub(super) const MAX_ENTRIES: usize = 200;
const CONTINUING_OPERATORS: [char; 8] = ['+', '-', '−', '*', '×', '/', '÷', '^'];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TapeEntry {
    pub expression: String,
    pub result: Number,
}

/// The last calculations, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tape {
    entries: VecDeque<TapeEntry>,
}

impl Tape {
    /// Computes and records `input`. An input that starts with an operator continues from the last result, and `ans`
    /// stands for it.
    ///
    /// # Errors
    /// A [`CalcError`]; nothing is recorded then.
    pub fn push(&mut self, input: &str) -> Result<Number, CalcError> {
        let typed = input.trim();
        let entry = match self.last_result() {
            Some(last) if typed.starts_with(CONTINUING_OPERATORS) => continued(last, typed)?,
            previous => TapeEntry {
                result: evaluate_after(typed, previous)?,
                expression: typed.to_owned(),
            },
        };
        let result = entry.result;
        if self.entries.len() == MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
        Ok(result)
    }

    #[must_use]
    pub fn last_result(&self) -> Option<Number> {
        self.entries.back().map(|entry| entry.result)
    }

    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &TapeEntry> {
        self.entries.iter()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn continued(last: Number, typed: &str) -> Result<TapeEntry, CalcError> {
    let start = if last.value() < 0.0 {
        format!("({last})")
    } else {
        last.to_string()
    };
    Ok(TapeEntry {
        result: evaluate_after(&format!("ans {typed}"), Some(last))?,
        expression: format!("{start} {typed}"),
    })
}
