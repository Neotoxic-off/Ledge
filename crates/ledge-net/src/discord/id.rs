//! Identifiers that Discord gives, kept as text because JSON numbers would lose digits.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const MAX_DIGITS: usize = 20;

/// Any Discord identifier: a decimal number.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
struct Snowflake(String);

impl TryFrom<String> for Snowflake {
    type Error = Error;

    fn try_from(id: String) -> Result<Self> {
        let has_valid_length = (1..=MAX_DIGITS).contains(&id.len());
        if has_valid_length && id.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(Self(id))
        } else {
            Err(Error::InvalidInput("a Discord id must be a number"))
        }
    }
}

/// The "Application ID" of the user's own Discord application.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClientId(Snowflake);

impl ClientId {
    /// # Errors
    /// When `id` is not a number.
    pub fn parse(id: &str) -> Result<Self> {
        id.to_owned().try_into().map(Self)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChannelId(Snowflake);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UserId(Snowflake);

/// Opaque, and sent back unchanged: not for display.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(String);

#[cfg(test)]
mod tests {
    use super::ClientId;

    #[test]
    fn client_id_accepts_only_numbers() {
        assert!(ClientId::parse("192741864418312192").is_ok());
        for refused in ["", "12a", "-1", "123456789012345678901"] {
            assert!(ClientId::parse(refused).is_err(), "{refused}");
        }
    }
}
