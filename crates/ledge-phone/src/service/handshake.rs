//! Opens verified links. The device id and the version are checked before TLS, in the certificate and after TLS.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Instant;

use super::Shared;
use super::discovery::{MAX_IDENTITY_BYTES, PAUSE_AFTER_ERROR};
use super::limits::{RateLimit, Slots, is_local};
use super::state::Link;
use crate::greeting::PeerGreeting;
use crate::tls::channel::Channel;
use crate::tls::lines::{Line, LineReader};
use crate::tls::timed::{TimedStream, Wait};
use crate::tls::{ExpectedPeer, Side, lock};

const READ_BYTES: usize = 1024;

/// A verified link, with what was already received on it.
pub(super) struct OpenedLink {
    pub(super) link: Arc<Link>,
    pub(super) lines: LineReader,
}

fn refused(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

impl Shared {
    pub(super) fn accept_connections(self: &Arc<Self>, listener: &TcpListener) {
        let handshakes = Slots::new(super::MAX_INCOMING_HANDSHAKES);
        let mut rate_limit = RateLimit::new(self.config.timing.connection_gap);
        while !self.runtime.is_stopping() {
            match listener.accept() {
                Ok((tcp, sender)) => {
                    if is_local(sender.ip()) && rate_limit.allows(sender.ip(), Instant::now()) {
                        self.welcome(tcp, &handshakes);
                    }
                }
                Err(_) => thread::sleep(PAUSE_AFTER_ERROR),
            }
        }
    }

    fn welcome(self: &Arc<Self>, tcp: TcpStream, handshakes: &Slots) {
        let Some(slot) = handshakes.take() else {
            return;
        };
        let shared = Arc::clone(self);
        let answer = move || {
            let opened = shared.answer(tcp);
            drop(slot);
            shared.serve(opened);
        };
        // Without a thread the connection is closed, and the phone tries again.
        self.runtime.spawn("answer", answer).ok();
    }

    /// The phone connected to us: it speaks first, and we are the TLS client.
    fn answer(&self, tcp: TcpStream) -> io::Result<OpenedLink> {
        let shared_tcp = self.runtime.track(tcp)?;
        let line = read_plain_line(&shared_tcp, Wait::at_most(self.config.timing.handshake))?;
        let greeting = PeerGreeting::parse(&line).ok_or_else(|| refused("invalid identity"))?;
        if greeting.device_id == self.own.device_id || !greeting.is_for(&self.own.device_id) {
            return Err(refused("the connection is not for this device"));
        }
        self.secure(shared_tcp, Side::Client, &greeting)
    }

    /// We heard the phone and connect to it: we speak first, and we are the TLS server.
    pub(super) fn connect(
        &self,
        address: SocketAddr,
        greeting: &PeerGreeting,
    ) -> io::Result<OpenedLink> {
        let limit = self.config.timing.handshake;
        let tcp = self
            .runtime
            .track(TcpStream::connect_timeout(&address, limit)?)?;
        let request = self.greeting().connection_request(greeting)?;
        TimedStream {
            tcp: &tcp,
            wait: Wait::at_most(limit),
        }
        .write_all(&request)?;
        self.secure(tcp, Side::Server, greeting)
    }

    fn secure(
        &self,
        tcp: Arc<TcpStream>,
        side: Side,
        claimed: &PeerGreeting,
    ) -> io::Result<OpenedLink> {
        let limit = self.config.timing.handshake;
        let address = tcp.peer_addr()?.ip();
        let pinned = lock(&self.state).pinned_certificate(&claimed.device_id);
        let peer = ExpectedPeer {
            id: claimed.device_id.clone(),
            pinned,
        };
        let channel = Channel::open(tcp, side, &self.own, peer, limit)?;
        channel.write(&self.greeting().full_identity()?)?;

        let mut lines = LineReader::default();
        let proven = read_identity(&channel, &mut lines, Wait::at_most(limit))?;
        if proven.device_id != claimed.device_id
            || proven.protocol_version != claimed.protocol_version
        {
            return Err(refused("the identity changed during the handshake"));
        }
        let certificate = channel
            .peer_certificate()
            .ok_or_else(|| refused("no certificate"))?;
        let link = Link {
            name: proven.display_name(),
            id: proven.device_id,
            address,
            certificate,
            channel,
            was_told_unpaired: AtomicBool::new(false),
        };
        Ok(OpenedLink {
            link: Arc::new(link),
            lines,
        })
    }
}

fn read_identity(
    channel: &Channel,
    lines: &mut LineReader,
    wait: Wait,
) -> io::Result<PeerGreeting> {
    match lines.next(channel, || MAX_IDENTITY_BYTES, wait)? {
        Line::Complete(line) => {
            PeerGreeting::parse(&line).ok_or_else(|| refused("invalid identity"))
        }
        Line::TooLong => Err(refused("identity too long")),
    }
}

/// Nothing may follow the line, because the phone then waits for our TLS greeting.
fn read_plain_line(tcp: &TcpStream, wait: Wait) -> io::Result<Vec<u8>> {
    let mut stream = TimedStream { tcp, wait };
    let mut line = Vec::new();
    let mut bytes = [0; READ_BYTES];
    loop {
        let count = stream.read(&mut bytes)?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        line.extend_from_slice(&bytes[..count]);
        if line.len() > MAX_IDENTITY_BYTES {
            return Err(refused("identity too long"));
        }
        match line.iter().position(|&byte| byte == b'\n') {
            Some(end) if end + 1 == line.len() => return Ok(line),
            Some(_) => return Err(refused("data after the identity")),
            None => {}
        }
    }
}
