//! Translation between the packets of the KDE Connect plugins and the events and requests of Ledge.

pub(crate) mod battery;
pub(crate) mod call;
pub(crate) mod clipboard;
pub(crate) mod notification;
pub(crate) mod request;
pub(crate) mod sms;

use crate::event::EventKind;
use crate::packet::{Packet, PacketKind};

/// Longest name, title or address in an event.
pub(crate) const MAX_LINE_CHARS: usize = 200;
/// Longest message body in an event.
const MAX_TEXT_CHARS: usize = 10_000;

/// Returns `None` for packets that are unknown, malformed or handled elsewhere.
pub(crate) fn read(packet: Packet) -> Option<EventKind> {
    match packet.kind {
        PacketKind::Battery => packet.into_body().as_ref().map(battery::read),
        PacketKind::Clipboard => packet.into_body().as_ref().map(clipboard::read_change),
        PacketKind::ClipboardConnect => packet
            .into_body()
            .as_ref()
            .and_then(clipboard::read_at_connection),
        PacketKind::Notification => packet.into_body().and_then(notification::read),
        PacketKind::SmsMessages => packet.into_body().map(sms::read),
        PacketKind::Telephony => packet.into_body().and_then(call::read),
        _ => None,
    }
}

#[cfg(test)]
fn read_json(kind: PacketKind, body: &serde_json::Value) -> Option<EventKind> {
    crate::packet::encode(kind, body)
        .ok()
        .and_then(|line| Packet::parse(&line))
        .and_then(read)
}
