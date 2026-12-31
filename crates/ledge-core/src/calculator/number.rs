//! Results of the calculator, shown without rounding noise.

use std::fmt;

use serde::{Deserialize, Serialize};

const GROUP_LENGTH: usize = 3;
/// Sizes written in full; the others use an exponent.
const SMALLEST_IN_FULL: f64 = 1e-6;
const LARGEST_IN_FULL: f64 = 1e15;
/// From this size, ten decimals are more precise than twelve digits.
const SMALLEST_WITH_DECIMALS: f64 = 1e-3;

/// A finite number. It is displayed as `1,234.5`; use [`Number::to_plain`] to copy it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Number(f64);

impl Number {
    pub(super) const fn new(value: f64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> f64 {
        self.0
    }

    /// `1234.5` without separators: `0.1 + 0.2` gives `0.3`.
    #[must_use]
    pub fn to_plain(self) -> String {
        let size = self.0.abs();
        if size < f64::MIN_POSITIVE {
            return "0".to_owned();
        }
        let rounded = self.without_noise();
        if (SMALLEST_IN_FULL..LARGEST_IN_FULL).contains(&size) {
            rounded.to_string()
        } else {
            format!("{rounded:e}")
        }
    }

    fn without_noise(self) -> f64 {
        let value = self.0;
        if (SMALLEST_WITH_DECIMALS..LARGEST_IN_FULL).contains(&value.abs()) {
            let fifteen_digits = reparse(&format!("{value:.14e}"), value);
            reparse(&format!("{fifteen_digits:.10}"), value)
        } else {
            reparse(&format!("{value:.11e}"), value)
        }
    }
}

fn reparse(rounded: &str, exact: f64) -> f64 {
    rounded.parse().unwrap_or(exact)
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plain = self.to_plain();
        if plain.contains('e') {
            return f.write_str(&plain);
        }
        let digits = plain.trim_start_matches('-');
        let sign = &plain[..plain.len() - digits.len()];
        let (whole, decimals) = digits.split_at(digits.find('.').unwrap_or(digits.len()));
        write!(f, "{sign}{}{decimals}", grouped(whole))
    }
}

fn grouped(whole: &str) -> String {
    let mut output = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(GROUP_LENGTH) {
            output.push(',');
        }
        output.push(digit);
    }
    output
}
