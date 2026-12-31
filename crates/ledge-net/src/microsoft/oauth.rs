//! Requests for the user's own application. They hold no client secret, because it has none.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Instant,
};

use ureq::Agent;

use super::{
    ApplicationId, DeviceCode, Failure, Tokens,
    answer::{Reply, read_code, read_reply, read_tokens},
    poll::{Step, next_step},
};
use crate::{Bytes, Error, Result, Secret, SecureUrl, http};

pub const MICROSOFT_URL: &str = "https://login.microsoftonline.com";

const CODE_PATH: &str = "/consumers/oauth2/v2.0/devicecode";
const TOKEN_PATH: &str = "/consumers/oauth2/v2.0/token";
const CODE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Reading mail over IMAP, and a refresh token to go on without the user.
const SCOPE: &str = "https://outlook.office.com/IMAP.AccessAsUser.All offline_access";
const MAX_ANSWER: Bytes = Bytes(64 * 1024);

pub struct OAuth {
    agent: Agent,
    service: SecureUrl,
    application: ApplicationId,
}

impl OAuth {
    /// `service` is normally [`MICROSOFT_URL`].
    #[must_use]
    pub fn new(service: SecureUrl, application: ApplicationId) -> Self {
        Self {
            agent: http::internet_agent(),
            service,
            application,
        }
    }

    /// Starts a sign-in.
    ///
    /// # Errors
    /// When the request fails or Microsoft refuses the application.
    pub fn ask_code(&self) -> Result<DeviceCode> {
        read_code(&self.granted(CODE_PATH, &[("scope", SCOPE)])?)
    }

    /// Waits until the user has signed in, or until `stop` is closed.
    ///
    /// # Errors
    /// [`Error::Microsoft`] when the user refuses or the code expires, and [`Error::Cancelled`].
    pub fn wait(&self, code: &DeviceCode, stop: &Receiver<()>) -> Result<Tokens> {
        let deadline = Instant::now() + code.life;
        let form = [
            ("grant_type", CODE_GRANT),
            ("device_code", code.device.expose()),
        ];
        let mut interval = code.interval;
        while Instant::now() < deadline {
            if stop.recv_timeout(interval) != Err(RecvTimeoutError::Timeout) {
                return Err(Error::Cancelled);
            }
            match next_step(self.request(TOKEN_PATH, &form), interval)? {
                Step::Granted(content) => return read_tokens(&content),
                Step::AskAfter(next) => interval = next,
            }
        }
        Err(Failure::CodeExpired.into())
    }

    /// # Errors
    /// When the request fails, or with [`Failure::AccessEnded`] when the user must sign in again.
    pub(super) fn refresh(&self, refresh_token: &Secret) -> Result<Tokens> {
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.expose()),
            ("scope", SCOPE),
        ];
        read_tokens(&self.granted(TOKEN_PATH, &form)?)
    }

    fn granted(&self, path: &str, form: &[(&str, &str)]) -> Result<Vec<u8>> {
        match self.request(path, form)? {
            Reply::Granted(content) => Ok(content),
            Reply::Pending | Reply::SlowDown => Err(Error::Protocol(
                "Microsoft waits for a sign-in nobody began",
            )),
        }
    }

    fn request(&self, path: &str, form: &[(&str, &str)]) -> Result<Reply> {
        let application = [("client_id", self.application.as_str())];
        let response = self
            .agent
            .post(self.service.join(path))
            .send_form(application.iter().chain(form).copied())?;
        let status = response.status();
        read_reply(status, http::read_body(response, MAX_ANSWER)?)
    }
}
