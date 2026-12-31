//! The `kdeconnect.identity` packets that open a connection: broadcast, plain TCP, then again over TLS.

use serde::{Deserialize, Serialize};

use crate::identity::device_id::DeviceId;
use crate::lenient::Integer;
use crate::packet::{Packet, PacketKind, encode};
use crate::text::clean_line;

const MAX_NAME_CHARS: usize = 32;
const NAME_PUNCTUATION: [char; 14] = [
    '"', '\'', ',', ';', ':', '.', '!', '?', '(', ')', '[', ']', '<', '>',
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(from = "Integer")]
pub(crate) struct ProtocolVersion(i64);

impl ProtocolVersion {
    /// The version Ledge speaks, and the oldest one it accepts.
    pub(crate) const OURS: Self = Self(8);
}

impl From<Integer> for ProtocolVersion {
    fn from(number: Integer) -> Self {
        Self(number.0)
    }
}

/// What a phone says about itself.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PeerGreeting {
    pub(crate) device_id: DeviceId,
    pub(crate) protocol_version: ProtocolVersion,
    device_name: Option<String>,
    pub(crate) tcp_port: Option<u16>,
    target_device_id: Option<DeviceId>,
    target_protocol_version: Option<ProtocolVersion>,
}

impl PeerGreeting {
    /// Returns `None` for anything else than a well-formed identity of a supported version.
    pub(crate) fn parse(line: &[u8]) -> Option<Self> {
        let packet = Packet::parse(line).filter(|packet| packet.kind == PacketKind::Identity)?;
        packet
            .into_body()
            .filter(|greeting: &Self| greeting.protocol_version >= ProtocolVersion::OURS)
    }

    pub(crate) fn is_for(&self, own: &DeviceId) -> bool {
        self.target_device_id.as_ref() == Some(own)
            && self
                .target_protocol_version
                .is_none_or(|version| version == ProtocolVersion::OURS)
    }

    pub(crate) fn display_name(&self) -> String {
        display_name(self.device_name.as_deref().unwrap_or_default())
    }
}

/// Applies the character and length rules of the protocol to a device name.
pub(crate) fn display_name(raw: &str) -> String {
    clean_line(&raw.replace(NAME_PUNCTUATION, ""), MAX_NAME_CHARS)
}

/// How this computer presents itself.
pub(crate) struct OwnGreeting<'a> {
    pub(crate) id: &'a DeviceId,
    pub(crate) name: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Announcement<'a> {
    device_id: &'a DeviceId,
    /// Not used by protocol 8, but older validations refuse a packet without it.
    device_name: &'a str,
    protocol_version: ProtocolVersion,
    tcp_port: u16,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionRequest<'a> {
    device_id: &'a DeviceId,
    device_name: &'a str,
    protocol_version: ProtocolVersion,
    target_device_id: &'a DeviceId,
    target_protocol_version: ProtocolVersion,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FullIdentity<'a> {
    device_id: &'a DeviceId,
    device_name: &'a str,
    device_type: &'static str,
    protocol_version: ProtocolVersion,
    incoming_capabilities: [PacketKind; PacketKind::INCOMING.len()],
    outgoing_capabilities: [PacketKind; PacketKind::OUTGOING.len()],
}

impl OwnGreeting<'_> {
    pub(crate) fn announcement(&self, tcp_port: u16) -> serde_json::Result<Vec<u8>> {
        let body = Announcement {
            device_id: self.id,
            device_name: self.name,
            protocol_version: ProtocolVersion::OURS,
            tcp_port,
        };
        encode(PacketKind::Identity, &body)
    }

    pub(crate) fn connection_request(&self, target: &PeerGreeting) -> serde_json::Result<Vec<u8>> {
        let body = ConnectionRequest {
            device_id: self.id,
            device_name: self.name,
            protocol_version: ProtocolVersion::OURS,
            target_device_id: &target.device_id,
            target_protocol_version: target.protocol_version,
        };
        encode(PacketKind::Identity, &body)
    }

    pub(crate) fn full_identity(&self) -> serde_json::Result<Vec<u8>> {
        let body = FullIdentity {
            device_id: self.id,
            device_name: self.name,
            device_type: "desktop",
            protocol_version: ProtocolVersion::OURS,
            incoming_capabilities: PacketKind::INCOMING,
            outgoing_capabilities: PacketKind::OUTGOING,
        };
        encode(PacketKind::Identity, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse(version: &Value) -> Option<PeerGreeting> {
        let body = json!({ "deviceId": "a".repeat(32), "protocolVersion": version });
        PeerGreeting::parse(&encode(PacketKind::Identity, &body).ok()?)
    }

    #[test]
    fn greeting_accepts_version_eight_and_newer_only() {
        assert!(
            parse(&json!(8)).is_some()
                && parse(&json!("8")).is_some()
                && parse(&json!(9)).is_some()
        );
        assert!(
            parse(&json!(7)).is_none()
                && parse(&json!(-1)).is_none()
                && parse(&json!(null)).is_none()
        );
    }

    #[test]
    fn display_name_follows_the_protocol_rules() {
        assert_eq!(
            display_name("My <b>phone</b>:\u{202E} \"x\""),
            "My bphone/b x"
        );
        assert_eq!(
            display_name(&"é".repeat(40)).chars().count(),
            MAX_NAME_CHARS
        );
    }
}
