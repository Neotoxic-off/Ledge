//! Which server to use, and as whom.

use rustls::pki_types::ServerName;

use super::SignIn;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostName(String);

impl HostName {
    /// # Errors
    /// When `host` is not a valid name. A port is refused too: it is always 993.
    pub fn parse(host: &str) -> Result<Self> {
        ServerName::try_from(host)
            .map(|_| Self(host.to_owned()))
            .map_err(|_| Error::InvalidInput("the mail server name is not valid"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    Gmail,
    ICloud,
    Yahoo,
    /// Outlook.com, Hotmail, Live and MSN.
    Outlook,
    Custom(HostName),
}

impl Provider {
    #[must_use]
    pub fn host(&self) -> &str {
        match self {
            Self::Gmail => "imap.gmail.com",
            Self::ICloud => "imap.mail.me.com",
            Self::Yahoo => "imap.mail.yahoo.com",
            Self::Outlook => "outlook.office365.com",
            Self::Custom(host) => &host.0,
        }
    }
}

#[derive(Clone)]
pub struct Account {
    pub provider: Provider,
    pub sign_in: SignIn,
}

#[cfg(test)]
mod tests {
    use super::{HostName, Provider};

    #[test]
    fn host_name_refuses_a_port_and_garbage() {
        assert!(HostName::parse("mail.example.com").is_ok());
        for refused in ["", "mail.example.com:143", "a b", "https://example.com"] {
            assert!(HostName::parse(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn preset_hosts_are_valid_names() {
        for provider in [
            Provider::Gmail,
            Provider::ICloud,
            Provider::Yahoo,
            Provider::Outlook,
        ] {
            assert!(HostName::parse(provider.host()).is_ok(), "{provider:?}");
        }
    }
}
