//! Sockets that cannot block for ever.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// On Windows, closing a socket from another thread does not wake a read in progress, but makes the next one fail.
const READ_SLICE: Duration = Duration::from_secs(1);

/// How long a read or a write may take.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Wait {
    /// For each use of the socket.
    Idle(Duration),
    /// In total, so a peer cannot hold a thread by being slow.
    Until(Instant),
}

impl Wait {
    pub(crate) fn at_most(limit: Duration) -> Self {
        Self::Until(Instant::now() + limit)
    }

    fn remaining(self) -> io::Result<Duration> {
        let remaining = match self {
            Self::Idle(limit) => limit,
            Self::Until(deadline) => deadline.saturating_duration_since(Instant::now()),
        };
        if remaining.is_zero() {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(remaining)
        }
    }
}

pub(crate) fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

pub(crate) struct TimedStream<'a> {
    pub(crate) tcp: &'a TcpStream,
    pub(crate) wait: Wait,
}

impl Read for TimedStream<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let wait = Wait::at_most(self.wait.remaining()?);
        loop {
            let slice = wait.remaining()?.min(READ_SLICE);
            self.tcp.set_read_timeout(Some(slice))?;
            match self.tcp.read(bytes) {
                Err(error) if is_timeout(&error) => {}
                done => return done,
            }
        }
    }
}

impl Write for TimedStream<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.tcp.set_write_timeout(Some(self.wait.remaining()?))?;
        self.tcp.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}
