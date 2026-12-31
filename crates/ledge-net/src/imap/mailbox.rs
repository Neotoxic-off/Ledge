//! The inbox of one account, with its connection made again when it is lost.

use std::time::Duration;

use super::{
    Account, IdleOutcome, Mail, MessageId, Page, PageRequest,
    client::Client,
    tls::{self, TlsStream},
};
use crate::{Error, Result};

type Connect = Box<dyn Fn() -> Result<Client<TlsStream>> + Send>;

/// Connects again by itself, once per call, after a lost connection.
pub struct Mailbox {
    connect: Connect,
    client: Option<Client<TlsStream>>,
}

impl Mailbox {
    /// Connects and signs in.
    ///
    /// # Errors
    /// [`Error::Tls`] when the certificate is refused, in which case no secret was sent, and [`Error::LoginRefused`]
    /// when the password is. [`Error::Microsoft`] tells what a Microsoft mailbox needs.
    pub fn open(account: Account) -> Result<Self> {
        Self::with_connector(Box::new(move || {
            account
                .sign_in
                .open(|| tls::connect(account.provider.host()))
        }))
    }

    pub(super) fn with_connector(connect: Connect) -> Result<Self> {
        let client = Some(connect()?);
        Ok(Self { connect, client })
    }

    /// # Errors
    /// When the connection fails twice or the server refuses.
    pub fn list(&mut self, request: PageRequest) -> Result<Page> {
        self.run(|client| client.list(request))
    }

    /// Downloads one mail without marking it read.
    ///
    /// # Errors
    /// When the connection fails twice or the message is gone.
    pub fn read(&mut self, id: MessageId) -> Result<Mail> {
        self.run(|client| client.read(id))
    }

    /// # Errors
    /// When the connection fails twice or the server refuses.
    pub fn mark_read(&mut self, id: MessageId) -> Result<()> {
        self.run(|client| client.mark_read(id))
    }

    /// Moves the mail to the trash folder. Deletes it for good only when the server has no such folder.
    ///
    /// # Errors
    /// When the connection fails twice or the server refuses.
    pub fn delete(&mut self, id: MessageId) -> Result<()> {
        self.run(|client| client.delete(id))
    }

    /// Waits for new mail during `timeout`, at most 29 minutes. Use short waits to stay able to stop.
    ///
    /// # Errors
    /// When the connection cannot be made again, or [`Error::Unsupported`] when the server has no IDLE.
    pub fn idle(&mut self, timeout: Duration) -> Result<IdleOutcome> {
        let outcome = self.connected()?.idle(timeout);
        if is_connection_lost(&outcome) {
            self.client = None;
            self.connected()?;
            return Ok(IdleOutcome::NewMail);
        }
        self.keep_if_usable(outcome)
    }

    fn run<T>(&mut self, action: impl Fn(&mut Client<TlsStream>) -> Result<T>) -> Result<T> {
        let mut outcome = action(self.connected()?);
        if is_connection_lost(&outcome) {
            self.client = None;
            outcome = action(self.connected()?);
        }
        self.keep_if_usable(outcome)
    }

    fn connected(&mut self) -> Result<&mut Client<TlsStream>> {
        let client = match self.client.take() {
            Some(client) => client,
            None => (self.connect)()?,
        };
        Ok(self.client.insert(client))
    }

    /// Drops a connection that is lost, or whose next answer could belong to an older command.
    fn keep_if_usable<T>(&mut self, outcome: Result<T>) -> Result<T> {
        let is_out_of_step = matches!(outcome, Err(Error::Protocol(_) | Error::TooLarge(_)));
        if is_out_of_step || is_connection_lost(&outcome) {
            self.client = None;
        }
        outcome
    }
}

fn is_connection_lost<T>(outcome: &Result<T>) -> bool {
    matches!(outcome, Err(Error::Io(_) | Error::Closed))
}
