//! Exact amounts of money.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const CODE_LENGTH: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoneyError {
    #[error("The amount is not valid")]
    Amount,
    #[error("The currency must be a three-letter code such as EUR")]
    Currency,
}

/// A three-letter code such as `EUR`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Currency(String);

impl Currency {
    /// # Errors
    /// `MoneyError::Currency` when the code is not three letters.
    pub fn parse(code: &str) -> Result<Self, MoneyError> {
        let code = code.trim().to_ascii_uppercase();
        let is_code = code.len() == CODE_LENGTH && code.bytes().all(|b| b.is_ascii_uppercase());
        is_code.then_some(Self(code)).ok_or(MoneyError::Currency)
    }

    #[must_use]
    pub fn code(&self) -> &str {
        &self.0
    }

    /// How many digits follow the decimal point.
    fn decimals(&self) -> usize {
        match self.code() {
            "JPY" | "KRW" | "VND" | "CLP" | "ISK" | "XAF" | "XOF" | "XPF" => 0,
            "BHD" | "JOD" | "KWD" | "OMR" | "TND" => 3,
            _ => 2,
        }
    }

    fn symbol(&self) -> Option<char> {
        match self.code() {
            "EUR" => Some('€'),
            "USD" => Some('$'),
            "GBP" => Some('£'),
            _ => None,
        }
    }
}

impl TryFrom<String> for Currency {
    type Error = MoneyError;

    fn try_from(code: String) -> Result<Self, MoneyError> {
        Self::parse(&code)
    }
}

impl From<Currency> for String {
    fn from(currency: Currency) -> Self {
        currency.0
    }
}

/// An amount in the smallest unit of its currency, so that sums are exact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    minor_units: u64,
    currency: Currency,
}

impl Money {
    /// Reads `13.99` or `13,99`.
    ///
    /// # Errors
    /// `MoneyError::Amount` when the amount is negative, too large or has too many decimals.
    pub fn parse(amount: &str, currency: Currency) -> Result<Self, MoneyError> {
        let amount = amount.trim().replace(',', ".");
        let (whole, cents) = amount.split_once('.').unwrap_or((&amount, ""));
        let decimals = currency.decimals();
        if whole.is_empty() || cents.len() > decimals {
            return Err(MoneyError::Amount);
        }
        let digits = format!("{whole}{cents:0<decimals$}");
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(MoneyError::Amount);
        }
        let minor_units = digits.parse().map_err(|_| MoneyError::Amount)?;
        Ok(Self {
            minor_units,
            currency,
        })
    }

    #[must_use]
    pub const fn currency(&self) -> &Currency {
        &self.currency
    }

    /// Adds an amount of the same currency.
    pub(super) fn plus(&self, other: &Self) -> Self {
        Self {
            minor_units: self.minor_units.saturating_add(other.minor_units),
            currency: self.currency.clone(),
        }
    }

    /// The amount times `multiplier / divisor`, rounded to the nearest. `divisor` is not 0.
    pub(super) fn scaled(&self, multiplier: u32, divisor: u32) -> Self {
        let divisor = u128::from(divisor.max(1));
        let scaled =
            (u128::from(self.minor_units) * u128::from(multiplier) + divisor / 2) / divisor;
        Self {
            minor_units: u64::try_from(scaled).unwrap_or(u64::MAX),
            currency: self.currency.clone(),
        }
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let decimals = self.currency.decimals();
        let digits = format!("{:0>width$}", self.minor_units, width = decimals + 1);
        let (whole, cents) = digits.split_at(digits.len() - decimals);
        let point = if decimals == 0 { "" } else { "." };
        match self.currency.symbol() {
            Some(symbol) => write!(f, "{symbol}{whole}{point}{cents}"),
            None => write!(f, "{whole}{point}{cents} {}", self.currency.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestResult;

    #[test]
    fn amounts_are_exact() -> TestResult {
        let cases = [
            ("13.99", "eur", "€13.99"),
            ("13,9", "USD", "$13.90"),
            ("0.05", "GBP", "£0.05"),
            ("500", "JPY", "500 JPY"),
            ("7", "CHF", "7.00 CHF"),
        ];
        for (amount, currency, shown) in cases {
            let money = Money::parse(amount, Currency::parse(currency)?)?;
            assert_eq!(money.to_string(), shown);
        }
        Ok(())
    }

    #[test]
    fn invalid_amounts_and_currencies_are_refused() -> TestResult {
        let euro = Currency::parse("EUR")?;
        for amount in [
            "",
            "-1",
            "1.234",
            "1.2.3",
            "a",
            "99999999999999999999",
            ".5",
        ] {
            let result = Money::parse(amount, euro.clone());
            assert_eq!(result, Err(MoneyError::Amount), "{amount}");
        }
        assert_eq!(Currency::parse("EURO"), Err(MoneyError::Currency));
        assert!(serde_json::from_str::<Currency>("\"€\"").is_err());
        Ok(())
    }
}
