//! User names and secrets.

use std::fmt;

/// A password or token. `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The clear text, only for sending it to its own service or storing it in Credential Manager.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(redacted)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserName(String);

impl UserName {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub struct Login {
    pub user: UserName,
    pub password: Secret,
}

#[cfg(test)]
mod tests {
    use super::{Login, Secret, UserName};

    #[test]
    fn debug_hides_the_password() {
        let login = Login {
            user: UserName::new("me"),
            password: Secret::new("hunter2"),
        };
        let shown = format!("{login:?}");
        assert!(shown.contains("Secret(redacted)"), "{shown}");
        assert!(!shown.contains("hunter2"), "{shown}");
    }
}
