//! Reads the packets of a verified link until it breaks.

use std::io;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use super::Shared;
use super::control::ControlMessage;
use super::handshake::OpenedLink;
use super::state::Link;
use crate::event::{EventKind, Trust};
use crate::feature;
use crate::feature::request::encode_resync;
use crate::packet::{Packet, PacketKind};
use crate::pairing::{PairMessage, Pairing};
use crate::tls::lines::{Line, LineReader};
use crate::tls::lock;
use crate::tls::timed::{Wait, is_timeout};

const MAX_PAIRED_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_UNPAIRED_LINE_BYTES: usize = 8192;
/// Pairing needs a few packets. A stranger that sends more is disconnected.
const MAX_UNPAIRED_LINES: usize = 64;
/// Phones ignore an empty line, and the system reports a dead link when nobody acknowledges it.
const PROBE: &[u8] = b"\n";

impl Shared {
    /// Runs a new link until its end. Handshakes that failed are not reported: any stranger can cause them.
    pub(super) fn serve(self: &Arc<Self>, opened: io::Result<OpenedLink>) {
        let Ok(OpenedLink { link, mut lines }) = opened else {
            return;
        };
        let Ok(trust) = lock(&self.state).add_link(Arc::clone(&link)) else {
            link.channel.close();
            return;
        };
        self.emit(
            &link.id,
            EventKind::Connected {
                name: link.name.clone(),
                trust,
            },
        );
        if trust == Trust::Paired {
            Self::request_notifications(&link);
        }
        self.read_packets(&link, &mut lines);
        link.channel.close();
        self.on_link_lost(&link);
    }

    /// A failure closes the link, which its reader notices.
    pub(super) fn request_notifications(link: &Link) {
        encode_resync()
            .map_err(io::Error::from)
            .and_then(|packet| link.channel.write(&packet))
            .ok();
    }

    fn trust_in(&self, link: &Link) -> Trust {
        lock(&self.state).trust(link)
    }

    fn read_packets(self: &Arc<Self>, link: &Arc<Link>, reader: &mut LineReader) {
        let wait = Wait::Idle(self.config.timing.idle);
        let max_line_bytes = || match self.trust_in(link) {
            Trust::Paired => MAX_PAIRED_LINE_BYTES,
            Trust::Unpaired => MAX_UNPAIRED_LINE_BYTES,
        };
        let mut unpaired_lines = 0;
        loop {
            let handled = match reader.next(&link.channel, max_line_bytes, wait) {
                Ok(Line::Complete(json)) => self.on_line(link, &json),
                Ok(Line::TooLong) => Ok(()),
                Err(error) if is_timeout(&error) => link.channel.write(PROBE),
                Err(error) => Err(error),
            };
            unpaired_lines = if self.trust_in(link) == Trust::Paired {
                0
            } else {
                unpaired_lines + 1
            };
            if handled.is_err() || unpaired_lines > MAX_UNPAIRED_LINES {
                return;
            }
        }
    }

    fn on_line(self: &Arc<Self>, link: &Arc<Link>, json: &[u8]) -> io::Result<()> {
        let Some(packet) = Packet::parse(json) else {
            return Ok(());
        };
        if packet.kind == PacketKind::Pair {
            return self.on_pair_packet(link, packet);
        }
        if self.trust_in(link) == Trust::Unpaired {
            return self.tell_unpaired(link);
        }
        match packet.kind {
            PacketKind::Share => self.on_shared_file(link, packet),
            PacketKind::Notification => self.on_notification(link, packet),
            _ => self.emit_feature(link, packet),
        }
        Ok(())
    }

    fn emit_feature(&self, link: &Link, packet: Packet) {
        if let Some(event) = feature::read(packet) {
            self.emit(&link.id, event);
        }
    }

    /// The phone believes it is paired. Told once, it forgets us and can ask again.
    fn tell_unpaired(&self, link: &Arc<Link>) -> io::Result<()> {
        let is_pairing = lock(&self.state).pairing(link) != Some(Pairing::Idle);
        if is_pairing || link.was_told_unpaired.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        link.send_pairing(PairMessage::Refused)
    }

    fn on_link_lost(&self, link: &Arc<Link>) {
        let mut state = lock(&self.state);
        if !state.remove_link(link) {
            return;
        }
        // When both sides connect at the same time, each may close the connection the other kept.
        if state.trust(link) == Trust::Paired {
            state.announce_at = Some(Instant::now() + self.config.timing.reconnect);
            self.tell_control(ControlMessage::Reschedule);
        }
        drop(state);
        self.emit(&link.id, EventKind::Disconnected);
    }
}
