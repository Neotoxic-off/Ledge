//! A progress between nothing and everything.

/// A number that is always from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Fraction(f64);

impl Fraction {
    pub const ZERO: Self = Self(0.0);
    pub const ONE: Self = Self(1.0);

    /// Brings `value` into range; something that is not a number becomes 0.
    #[must_use]
    pub const fn clamped(value: f64) -> Self {
        if value.is_nan() {
            Self::ZERO
        } else {
            Self(value.clamp(0.0, 1.0))
        }
    }

    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamped_keeps_the_value_in_range() {
        let cases = [(-1.0, 0.0), (0.5, 0.5), (7.0, 1.0), (f64::NAN, 0.0)];
        for (value, expected) in cases {
            assert!((Fraction::clamped(value).get() - expected).abs() < f64::EPSILON);
        }
    }
}
