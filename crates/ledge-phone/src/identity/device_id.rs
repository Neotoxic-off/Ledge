//! The identifier of a KDE Connect device.

use std::fmt;

use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use super::IdentityError;
use super::certificate::hexadecimal;

const LENGTHS: std::ops::RangeInclusive<usize> = 32..=38;
const RANDOM_BYTES: usize = 16;

/// 32 to 38 letters, digits, `_` or `-`.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(try_from = "String")]
pub struct DeviceId(String);

/// The text is not a [`DeviceId`].
#[derive(Debug, thiserror::Error)]
#[error("a device id has 32 to 38 letters, digits, `_` or `-`")]
pub struct InvalidDeviceId;

impl DeviceId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn random() -> Result<Self, IdentityError> {
        let mut bytes = [0; RANDOM_BYTES];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| IdentityError::Random)?;
        Ok(Self(hexadecimal(&bytes)))
    }
}

impl TryFrom<String> for DeviceId {
    type Error = InvalidDeviceId;

    fn try_from(id: String) -> Result<Self, InvalidDeviceId> {
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-');
        if LENGTHS.contains(&id.len()) && id.bytes().all(allowed) {
            Ok(Self(id))
        } else {
            Err(InvalidDeviceId)
        }
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_accepts_only_the_protocol_pattern() {
        let valid = |id: &str| DeviceId::try_from(id.to_owned()).is_ok();
        assert!(valid(&"a".repeat(32)) && valid(&"Z_-9".repeat(9)) && valid(&"a".repeat(38)));
        let with_new_line = format!("{}\n", "a".repeat(32));
        for id in [
            "",
            &"a".repeat(31),
            &"a".repeat(39),
            &"é".repeat(16),
            &with_new_line,
        ] {
            assert!(!valid(id), "{id}");
        }
    }
}
