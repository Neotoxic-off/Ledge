//! Signs in to a personal Microsoft account with a short code (RFC 8628), for its mail only.
//!
//! The user registers their own application. It is a public client: it has an id and no secret.

mod access;
mod answer;
mod id;
mod oauth;
mod poll;
#[cfg(test)]
mod tests;

pub use access::{Access, Keep};
pub use answer::{DeviceCode, Prompt, Tokens};
pub use id::ApplicationId;
pub use oauth::{MICROSOFT_URL, OAuth};

/// Why Microsoft does not give access to the mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("the user refused")]
    Declined,
    #[error("the code has expired")]
    CodeExpired,
    /// Its id is wrong, or it does not accept personal accounts or public client flows.
    #[error("the application is refused")]
    ApplicationRefused,
    /// The user has to sign in again.
    #[error("the access has ended")]
    AccessEnded,
    /// The mail server refuses a new token: another account, or IMAP is off in its settings.
    #[error("the mailbox refuses the token")]
    MailboxRefused,
}
