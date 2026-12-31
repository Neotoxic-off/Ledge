//! Amounts of data, speeds and dates.

use std::time::Duration;

use serde::{Deserialize, Serialize};

const MILLISECONDS_PER_SECOND: u128 = 1_000;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Bytes(pub u64);

impl Bytes {
    /// Some programs report a negative number for an unknown amount, which counts as zero.
    pub(crate) fn from_signed(amount: i64) -> Self {
        Self(u64::try_from(amount).unwrap_or(0))
    }

    /// `None` for zero, which stands for a size that is not known yet.
    pub(crate) fn known(self) -> Option<Self> {
        (self.0 > 0).then_some(self)
    }

    pub(crate) fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct BytesPerSecond(pub u64);

impl BytesPerSecond {
    pub(crate) fn from_signed(speed: i64) -> Self {
        Self(u64::try_from(speed).unwrap_or(0))
    }

    /// The average speed that gave `amount` in `elapsed`, zero when no time went by.
    pub(crate) fn average(amount: Bytes, elapsed: Duration) -> Self {
        let speed = (u128::from(amount.0) * MILLISECONDS_PER_SECOND)
            .checked_div(elapsed.as_millis())
            .unwrap_or(0);
        Self(u64::try_from(speed).unwrap_or(u64::MAX))
    }
}

/// Seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnixTime(pub i64);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Bytes, BytesPerSecond};

    #[test]
    fn average_speed_scales_to_one_second() {
        for (amount, milliseconds, expected) in [
            (500, 500, 1_000),
            (500, 0, 0),
            (0, 500, 0),
            (u64::MAX, 1, u64::MAX),
        ] {
            let elapsed = Duration::from_millis(milliseconds);
            let speed = BytesPerSecond::average(Bytes(amount), elapsed);
            assert_eq!(speed, BytesPerSecond(expected));
        }
    }
}
