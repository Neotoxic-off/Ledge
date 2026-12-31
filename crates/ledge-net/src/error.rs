//! The one error type of the crate.

use std::{io, time::Duration};

use crate::{PlainText, UnixTime, microsoft::Failure};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("connection failed: {0}")]
    Io(#[from] io::Error),
    /// The certificate or the TLS handshake was refused, before any secret was sent.
    #[error("secure connection refused: {0}")]
    Tls(#[from] rustls::Error),
    #[error("HTTP request failed: {0}")]
    Http(#[from] Box<ureq::Error>),
    #[error("unexpected HTTP status {0}")]
    Status(ureq::http::StatusCode),
    #[error("the other side closed the connection")]
    Closed,
    #[error("{0} is larger than allowed")]
    TooLarge(&'static str),
    #[error("unexpected answer: {0}")]
    Protocol(&'static str),
    /// The user has to sign in again.
    #[error("sign-in refused: {0}")]
    LoginRefused(PlainText),
    #[error("Microsoft sign-in: {0}")]
    Microsoft(#[from] Failure),
    #[error("request refused: {0}")]
    Refused(PlainText),
    #[error("invalid input: {0}")]
    InvalidInput(&'static str),
    /// The message is gone or the server renumbered the inbox.
    #[error("the message list changed, reload it")]
    StaleMessage,
    #[error("the server does not support {0}")]
    Unsupported(&'static str),
    /// GitHub answers the same for a missing repository, a private one, and one without a release.
    #[error("the repository is missing or private, or has no release: access is needed")]
    RepositoryAccessNeeded,
    #[error("too many requests, try again later")]
    RateLimited(Retry),
    /// The release lacks what a safe download needs.
    #[error("the release cannot be installed: {0}")]
    NotInstallable(&'static str),
    /// The bytes are not the announced ones. Nothing was kept.
    #[error("the download is damaged: {0}")]
    Corrupted(&'static str),
    #[error("cancelled")]
    Cancelled,
}

/// When a service that limits requests accepts the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    After(Duration),
    At(UnixTime),
    /// The service did not say.
    Unknown,
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        Self::Http(Box::new(error))
    }
}

/// True when a read with a timeout ended without data. Windows and Unix report different kinds.
pub(crate) fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}
