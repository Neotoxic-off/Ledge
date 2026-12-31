//! The identifier of the user's own application.

use crate::{Error, Result};

const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// The "Application (client) ID" of the registration page. It is not a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationId(String);

impl ApplicationId {
    /// # Errors
    /// When `id` is not made of 32 hexadecimal digits in five groups.
    pub fn parse(id: &str) -> Result<Self> {
        let has_valid_groups = id.split('-').map(str::len).eq(GROUPS);
        let has_valid_digits = id
            .bytes()
            .all(|byte| byte == b'-' || byte.is_ascii_hexdigit());
        if has_valid_groups && has_valid_digits {
            Ok(Self(id.to_owned()))
        } else {
            Err(Error::InvalidInput("the application id is not valid"))
        }
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::ApplicationId;

    #[test]
    fn application_id_accepts_only_the_form_that_microsoft_shows() {
        assert!(ApplicationId::parse("00001111-aaaa-2222-BBBB-3333cccc4444").is_ok());
        for refused in [
            "",
            "00001111aaaa2222bbbb3333cccc4444",
            "00001111-aaaa-2222-bbbb-3333cccc444g",
            "00001111-aaaa-2222-bbbb-3333cccc4444-",
            "0000111-1aaaa-2222-bbbb-3333cccc4444",
        ] {
            assert!(ApplicationId::parse(refused).is_err(), "{refused}");
        }
    }
}
