//! The mailboxes the user connected. Their passwords and tokens are in the Credential Manager.

use std::sync::Arc;

use ledge_net::{
    Login, Secret, SecureUrl, UserName,
    imap::{Account, HostName, Provider, SignIn},
    microsoft::{Access, ApplicationId, Keep, MICROSOFT_URL, OAuth},
};
use ledge_win::credentials::CredentialName;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub accounts: Vec<MailAccount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailAccount {
    pub address: MailAddress,
    pub server: MailServer,
}

/// In lower case, so that it names one account.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MailAddress(String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MailServer {
    Gmail,
    ICloud,
    Yahoo,
    /// With the id of the application that the user registered with Microsoft.
    Outlook(String),
    Other(String),
}

/// What an address says about its server.
#[derive(Debug, PartialEq, Eq)]
pub enum Guess {
    Known(MailServer),
    /// The usual name, which the user can correct.
    Likely(String),
    /// Accepts only the sign-in page of Microsoft, not a password.
    Microsoft,
}

impl MailSettings {
    /// The application of the latest Microsoft mailbox, which serves for the others too.
    pub fn application(&self) -> Option<&str> {
        let mut latest = self.accounts.iter().rev();
        latest.find_map(|account| account.server.application())
    }
}

impl MailAddress {
    pub fn parse(input: &str) -> Option<Self> {
        let address = input.trim().to_lowercase();
        let (user, domain) = address.rsplit_once('@')?;
        let is_plain = address
            .chars()
            .all(|character| character.is_ascii_graphic());
        let has_domain = HostName::parse(domain).is_ok() && domain.contains('.');
        (!user.is_empty() && is_plain && has_domain).then_some(Self(address))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn guess(&self) -> Guess {
        let domain = self.0.rsplit_once('@').map_or("", |(_, domain)| domain);
        let company = domain.split('.').next().unwrap_or_default();
        match (domain, company) {
            ("gmail.com" | "googlemail.com", _) => Guess::Known(MailServer::Gmail),
            ("icloud.com" | "me.com" | "mac.com", _) => Guess::Known(MailServer::ICloud),
            ("ymail.com" | "rocketmail.com", _) | (_, "yahoo") => Guess::Known(MailServer::Yahoo),
            (_, "outlook" | "hotmail" | "live" | "msn") => Guess::Microsoft,
            _ => Guess::Likely(format!("imap.{domain}")),
        }
    }

    pub fn credential(&self) -> CredentialName {
        CredentialName(format!("mail/{}", self.0))
    }
}

impl MailServer {
    /// Where the provider makes an app password.
    pub const fn password_page(&self) -> Option<&'static str> {
        match self {
            Self::Gmail => Some("https://myaccount.google.com/apppasswords"),
            Self::ICloud => Some("https://account.apple.com/account/manage"),
            Self::Yahoo => Some("https://login.yahoo.com/account/security"),
            Self::Outlook(_) | Self::Other(_) => None,
        }
    }

    pub fn application(&self) -> Option<&str> {
        match self {
            Self::Outlook(application) => Some(application),
            _ => None,
        }
    }

    fn provider(&self) -> ledge_net::Result<Provider> {
        Ok(match self {
            Self::Gmail => Provider::Gmail,
            Self::ICloud => Provider::ICloud,
            Self::Yahoo => Provider::Yahoo,
            Self::Outlook(_) => Provider::Outlook,
            Self::Other(host) => Provider::Custom(HostName::parse(host)?),
        })
    }
}

impl MailAccount {
    /// `secret` is an app password, or a refresh token that `keep` stores when Microsoft replaces it.
    pub fn with_secret(&self, secret: Secret, keep: Keep) -> ledge_net::Result<Account> {
        let user = UserName::new(self.address.as_str());
        let sign_in = match self.server.application() {
            Some(application) => {
                let access = Access::new(oauth(application)?, secret, keep);
                SignIn::Microsoft(user, Arc::new(access))
            }
            None => SignIn::Password(Login {
                user,
                password: secret,
            }),
        };
        Ok(Account {
            provider: self.server.provider()?,
            sign_in,
        })
    }
}

pub fn oauth(application: &str) -> ledge_net::Result<OAuth> {
    let service = SecureUrl::parse(MICROSOFT_URL)?;
    Ok(OAuth::new(service, ApplicationId::parse(application)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_follows_from_the_address() {
        let guess = |address| MailAddress::parse(address).map(|address| address.guess());
        assert_eq!(
            guess(" Me@Gmail.com "),
            Some(Guess::Known(MailServer::Gmail))
        );
        assert_eq!(guess("a@yahoo.fr"), Some(Guess::Known(MailServer::Yahoo)));
        assert_eq!(guess("a@hotmail.fr"), Some(Guess::Microsoft));
        let likely = Guess::Likely("imap.example.org".to_owned());
        assert_eq!(guess("a@example.org"), Some(likely));
    }

    #[test]
    fn a_microsoft_mailbox_keeps_its_application() -> Result<(), Box<dyn std::error::Error>> {
        let id = "00001111-aaaa-2222-bbbb-3333cccc4444";
        let address = MailAddress::parse("a@live.com").ok_or("not an address")?;
        let server = MailServer::Outlook(id.to_owned());
        let settings = MailSettings {
            accounts: vec![MailAccount { address, server }],
        };
        let text = serde_json::to_string(&settings)?;
        let read: MailSettings = serde_json::from_str(&text)?;
        assert_eq!(read, settings);
        assert_eq!(read.application(), Some(id));
        let account = read.accounts[0].with_secret(Secret::new("r"), Box::new(|_, _| {}))?;
        assert!(matches!(account.sign_in, SignIn::Microsoft(..)));
        Ok(())
    }

    #[test]
    fn what_is_not_an_address_is_refused() {
        for input in ["", "a", "@b.c", "a@", "a@b", "a b@c.d", "a@b.c\r\nLOGIN"] {
            assert_eq!(MailAddress::parse(input), None, "{input}");
        }
    }
}
