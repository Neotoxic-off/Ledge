//! Finds phones with UDP broadcasts. A datagram proves nothing: it only starts a connection.

use std::net::IpAddr;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::Shared;
use super::limits::{RateLimit, is_local};
use crate::greeting::PeerGreeting;

pub(super) const MAX_IDENTITY_BYTES: usize = 8192;
/// A larger datagram than the buffer is an error on Windows, so any of them must fit.
const MAX_DATAGRAM_BYTES: usize = 65_535;
/// Keeps a socket that always fails from using a whole processor core.
pub(super) const PAUSE_AFTER_ERROR: Duration = Duration::from_millis(10);

impl Shared {
    /// Discovery is best effort: a target that cannot be reached now is announced to again later.
    pub(super) fn announce(&self) {
        let Ok(announcement) = self.greeting().announcement(self.packet_port) else {
            return;
        };
        for target in &self.config.network.announce_to {
            self.discovery.send_to(&announcement, target).ok();
        }
    }

    pub(super) fn hear_announcements(self: &Arc<Self>) {
        let mut datagram = vec![0; MAX_DATAGRAM_BYTES];
        let mut rate_limit = RateLimit::new(self.config.timing.connection_gap);
        while !self.runtime.is_stopping() {
            match self.discovery.recv_from(&mut datagram) {
                Ok((length, sender)) => {
                    self.on_announcement(&datagram[..length], sender.ip(), &mut rate_limit);
                }
                // Windows reports here that an earlier announcement found nobody.
                Err(_) => thread::sleep(PAUSE_AFTER_ERROR),
            }
        }
    }

    fn on_announcement(
        self: &Arc<Self>,
        datagram: &[u8],
        sender: IpAddr,
        rate_limit: &mut RateLimit,
    ) {
        if datagram.len() > MAX_IDENTITY_BYTES || !is_local(sender) {
            return;
        }
        let Some(greeting) = PeerGreeting::parse(datagram) else {
            return;
        };
        let peer_ports = &self.config.network.peer_ports;
        let Some(port) = greeting.tcp_port.filter(|port| peer_ports.contains(port)) else {
            return;
        };
        if greeting.device_id == self.own.device_id || !rate_limit.allows(sender, Instant::now()) {
            return;
        }
        let Some(slot) = self.outgoing_handshakes.take() else {
            return;
        };
        let shared = Arc::clone(self);
        let connect = move || {
            let opened = shared.connect((sender, port).into(), &greeting);
            drop(slot);
            shared.serve(opened);
        };
        // Without a thread the phone is ignored, and it can still connect to us.
        self.runtime.spawn("connect", connect).ok();
    }
}
