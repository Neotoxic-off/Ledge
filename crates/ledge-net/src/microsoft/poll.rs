//! When to ask again while the user signs in.

use std::time::Duration;

use ureq::http::StatusCode;

use super::answer::Reply;
use crate::{Error, Result};

/// The protocol adds this for every `slow_down`.
const BACK_OFF: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Granted(Vec<u8>),
    /// Asks again after this time, which also becomes the usual one.
    AskAfter(Duration),
}

/// Fails when asking again is useless.
pub(super) fn next_step(reply: Result<Reply>, interval: Duration) -> Result<Step> {
    match reply {
        Ok(Reply::Granted(content)) => Ok(Step::Granted(content)),
        Ok(Reply::Pending) => Ok(Step::AskAfter(interval)),
        Ok(Reply::SlowDown) => Ok(Step::AskAfter(interval + BACK_OFF)),
        Err(error) if is_passing(&error) => Ok(Step::AskAfter(interval + BACK_OFF)),
        Err(error) => Err(error),
    }
}

/// True for a lost network or a busy service, which must not end the sign-in.
fn is_passing(error: &Error) -> bool {
    match error {
        Error::Io(_) | Error::Http(_) => true,
        Error::Status(status) => {
            status.is_server_error() || *status == StatusCode::TOO_MANY_REQUESTS
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::{microsoft::Failure, test_http::TestResult};

    const INTERVAL: Duration = Duration::from_secs(5);
    const SLOWER: Duration = Duration::from_secs(10);

    #[test]
    fn the_wait_follows_the_answer() -> TestResult {
        let lost = Error::Io(io::ErrorKind::TimedOut.into());
        let busy = Error::Status(StatusCode::SERVICE_UNAVAILABLE);
        let limited = Error::Status(StatusCode::TOO_MANY_REQUESTS);
        for (reply, expected) in [
            (Ok(Reply::Pending), INTERVAL),
            (Ok(Reply::SlowDown), SLOWER),
            (Err(lost), SLOWER),
            (Err(busy), SLOWER),
            (Err(limited), SLOWER),
        ] {
            assert_eq!(next_step(reply, INTERVAL)?, Step::AskAfter(expected));
        }
        Ok(())
    }

    #[test]
    fn a_final_answer_ends_the_wait() -> TestResult {
        let granted = next_step(Ok(Reply::Granted(b"x".to_vec())), INTERVAL)?;
        assert_eq!(granted, Step::Granted(b"x".to_vec()));
        for error in [
            Error::Microsoft(Failure::Declined),
            Error::Microsoft(Failure::CodeExpired),
            Error::Status(StatusCode::NOT_FOUND),
            Error::Protocol("x"),
        ] {
            assert!(next_step(Err(error), INTERVAL).is_err());
        }
        Ok(())
    }
}
