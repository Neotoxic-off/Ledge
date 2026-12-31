//! A small whole number between two limits, checked when it is read from a file.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Bounded<const MIN: u8, const MAX: u8>(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("this number goes from {min} to {max}")]
pub struct OutOfBounds {
    min: u8,
    max: u8,
}

impl<const MIN: u8, const MAX: u8> Bounded<MIN, MAX> {
    pub const MIN: Self = Self(MIN);
    pub const MAX: Self = Self(MAX);

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl<const MIN: u8, const MAX: u8> TryFrom<u8> for Bounded<MIN, MAX> {
    type Error = OutOfBounds;

    fn try_from(number: u8) -> Result<Self, OutOfBounds> {
        let is_valid = (MIN..=MAX).contains(&number);
        is_valid
            .then_some(Self(number))
            .ok_or(OutOfBounds { min: MIN, max: MAX })
    }
}

impl<const MIN: u8, const MAX: u8> From<Bounded<MIN, MAX>> for u8 {
    fn from(number: Bounded<MIN, MAX>) -> Self {
        number.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_out_of_its_limits_is_refused() {
        type Few = Bounded<2, 4>;
        assert!(Few::try_from(1).is_err());
        assert_eq!(Few::try_from(2), Ok(Few::MIN));
        assert_eq!(Few::try_from(4).map(Few::get), Ok(4));
        let text = Few::try_from(5).map_err(|error| error.to_string());
        assert_eq!(text, Err("this number goes from 2 to 4".to_owned()));
    }
}
