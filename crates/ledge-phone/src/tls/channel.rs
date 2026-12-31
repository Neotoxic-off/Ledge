//! An encrypted connection that one thread reads while others write.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::{Connection, Error};

use super::timed::{TimedStream, Wait};
use super::{ExpectedPeer, Side, connection, lock};
use crate::identity::Identity;

/// Smaller than the 16 KiB of plaintext rustls keeps, so that one read never fills it.
const READ_BYTES: usize = 4096;
const WRITE_BYTES: usize = 16 * 1024;

/// A connection whose peer was verified.
pub(crate) struct Channel {
    tcp: Arc<TcpStream>,
    tls: Mutex<Connection>,
}

impl Channel {
    /// Runs the whole handshake within `limit`, which then also bounds each write.
    pub(crate) fn open(
        tcp: Arc<TcpStream>,
        side: Side,
        own: &Identity,
        peer: ExpectedPeer,
        limit: Duration,
    ) -> io::Result<Self> {
        let mut tls = connection(side, own, peer, tcp.peer_addr()?.ip()).map_err(protocol_error)?;
        let mut stream = TimedStream {
            tcp: &tcp,
            wait: Wait::at_most(limit),
        };
        while tls.is_handshaking() {
            tls.complete_io(&mut stream)?;
        }
        tcp.set_write_timeout(Some(limit))?;
        Ok(Self {
            tcp,
            tls: Mutex::new(tls),
        })
    }

    pub(crate) fn peer_certificate(&self) -> Option<Vec<u8>> {
        lock(&self.tls)
            .peer_certificates()?
            .first()
            .map(|certificate| certificate.to_vec())
    }

    /// Returns 0 when the peer closed the connection properly.
    pub(crate) fn read(&self, bytes: &mut [u8], wait: Wait) -> io::Result<usize> {
        let mut encrypted = [0; READ_BYTES];
        loop {
            let decrypted = lock(&self.tls).reader().read(bytes);
            match decrypted {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                done => return done,
            }
            // The lock is free while waiting for the network, so other threads can write.
            let count = TimedStream {
                tcp: &self.tcp,
                wait,
            }
            .read(&mut encrypted)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.decrypt(&encrypted[..count])?;
        }
    }

    fn decrypt(&self, mut encrypted: &[u8]) -> io::Result<()> {
        let mut tls = lock(&self.tls);
        while !encrypted.is_empty() && tls.read_tls(&mut encrypted)? > 0 {
            let processed = tls.process_new_packets().map(|_| ());
            self.flush(&mut tls)?;
            processed.map_err(protocol_error)?;
        }
        Ok(())
    }

    fn flush(&self, tls: &mut Connection) -> io::Result<()> {
        while tls.wants_write() {
            tls.write_tls(&mut &*self.tcp)?;
        }
        Ok(())
    }

    /// Closes the connection on failure, because half a record may have been sent.
    pub(crate) fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let mut tls = lock(&self.tls);
        let written = bytes.chunks(WRITE_BYTES).try_for_each(|chunk| {
            tls.writer().write_all(chunk)?;
            self.flush(&mut tls)
        });
        if written.is_err() {
            self.close();
        }
        written
    }

    /// Says that everything was sent, then waits for the peer to close. Fails when the peer reports a TLS error.
    pub(crate) fn finish(&self, limit: Duration) -> io::Result<()> {
        self.say_goodbye()?;
        let wait = Wait::at_most(limit);
        let mut ignored = [0; READ_BYTES];
        loop {
            match self.read(&mut ignored, wait) {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::InvalidData => return Err(error),
                // Phones close the socket without the TLS goodbye.
                Err(_) => return Ok(()),
            }
        }
    }

    fn say_goodbye(&self) -> io::Result<()> {
        let mut tls = lock(&self.tls);
        tls.send_close_notify();
        self.flush(&mut tls)?;
        self.tcp.shutdown(Shutdown::Write)
    }

    pub(crate) fn close(&self) {
        // Fails only when the connection is already closed.
        self.tcp.shutdown(Shutdown::Both).ok();
    }
}

fn protocol_error(error: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

/// Reads the data of a payload connection.
pub(crate) struct ChannelReader<'a> {
    pub(crate) channel: &'a Channel,
    pub(crate) wait: Wait,
}

impl Read for ChannelReader<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.channel.read(bytes, self.wait)
    }
}
