//! Waiting for new mail with IDLE (RFC 2177).

use std::time::{Duration, Instant};

use super::{
    client::Client,
    session::{Transport, Until},
};
use crate::{Error, Result, error::is_timeout};

/// Servers may end an IDLE after 30 minutes.
const MAX_IDLE: Duration = Duration::from_mins(29);
/// Windows rounds a shorter read timeout down to zero, which means no timeout.
const MIN_WAIT: Duration = Duration::from_millis(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleOutcome {
    /// New mail, or a lost connection that may hide some: list the inbox again.
    NewMail,
    Quiet,
}

impl<S: Transport> Client<S> {
    pub(super) fn idle(&mut self, timeout: Duration) -> Result<IdleOutcome> {
        if !self.session.has_new_mail() {
            self.wait_for_mail(timeout.min(MAX_IDLE))?;
        }
        let outcome = if self.session.has_new_mail() {
            IdleOutcome::NewMail
        } else {
            IdleOutcome::Quiet
        };
        self.session.acknowledge_mail();
        Ok(outcome)
    }

    fn wait_for_mail(&mut self, timeout: Duration) -> Result<()> {
        if !self.supports("IDLE") {
            return Err(Error::Unsupported("IDLE"));
        }
        let tag = self.session.send("IDLE")?;
        self.session.finish(&tag, Until::Ready, |_| {})?;
        self.listen_until_mail(Instant::now() + timeout)?;
        self.session.write_line("DONE")?;
        self.session.finish(&tag, Until::Completed, |_| {})?;
        Ok(())
    }

    fn listen_until_mail(&mut self, deadline: Instant) -> Result<()> {
        while !self.session.has_new_mail() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining < MIN_WAIT {
                break;
            }
            match self.session.listen(remaining) {
                Err(Error::Io(error)) if is_timeout(&error) => break,
                listened => listened?,
            }
        }
        Ok(())
    }
}
