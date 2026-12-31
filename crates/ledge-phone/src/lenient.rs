//! Numbers and booleans that Android sometimes writes as strings.

use std::num::ParseIntError;
use std::str::ParseBoolError;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum NumberOrText {
    Number(i64),
    Text(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BooleanOrText {
    Boolean(bool),
    Text(String),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(try_from = "NumberOrText")]
pub(crate) struct Integer(pub(crate) i64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(try_from = "BooleanOrText")]
pub(crate) struct Flag(pub(crate) bool);

impl Flag {
    pub(crate) fn is_set(flag: Option<Self>) -> bool {
        flag == Some(Self(true))
    }
}

impl TryFrom<NumberOrText> for Integer {
    type Error = ParseIntError;

    fn try_from(value: NumberOrText) -> Result<Self, ParseIntError> {
        match value {
            NumberOrText::Number(number) => Ok(Self(number)),
            NumberOrText::Text(digits) => digits.parse().map(Self),
        }
    }
}

impl TryFrom<BooleanOrText> for Flag {
    type Error = ParseBoolError;

    fn try_from(value: BooleanOrText) -> Result<Self, ParseBoolError> {
        match value {
            BooleanOrText::Boolean(boolean) => Ok(Self(boolean)),
            BooleanOrText::Text(word) => word.parse().map(Self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_and_flag_accept_their_text_form_only() {
        let integer = |json: &str| serde_json::from_str::<Integer>(json).ok();
        assert_eq!(integer("8"), Some(Integer(8)));
        assert_eq!(integer("\"-8\""), Some(Integer(-8)));
        assert_eq!(integer("\"x\""), None);
        assert_eq!(integer("9223372036854775808"), None);
        let flag = |json: &str| serde_json::from_str::<Flag>(json).ok();
        assert_eq!(flag("true"), Some(Flag(true)));
        assert_eq!(flag("\"false\""), Some(Flag(false)));
        assert_eq!(flag("1"), None);
    }
}
