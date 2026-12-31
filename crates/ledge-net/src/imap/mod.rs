//! Reads the inbox over IMAP with implicit TLS on port 993. Never sends mail.

mod account;
mod client;
#[cfg(test)]
mod fake_server;
mod fetched;
mod framing;
mod idle;
mod mail;
mod mailbox;
mod message;
#[cfg(test)]
mod microsoft_tests;
mod session;
mod sign_in;
#[cfg(test)]
mod tests;
mod tls;
mod trash;

pub use account::{Account, HostName, Provider};
pub use idle::IdleOutcome;
pub use mail::{
    Completeness, Mail, MailSummary, MessageCount, MessageId, Page, PageRequest, ReadState,
};
pub use mailbox::Mailbox;
pub use sign_in::SignIn;
