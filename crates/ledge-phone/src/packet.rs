//! The JSON line that carries every message of the protocol.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) enum PacketKind {
    #[serde(rename = "kdeconnect.identity")]
    Identity,
    #[serde(rename = "kdeconnect.pair")]
    Pair,
    #[serde(rename = "kdeconnect.battery")]
    Battery,
    #[serde(rename = "kdeconnect.clipboard")]
    Clipboard,
    #[serde(rename = "kdeconnect.clipboard.connect")]
    ClipboardConnect,
    #[serde(rename = "kdeconnect.findmyphone.request")]
    Ring,
    #[serde(rename = "kdeconnect.notification")]
    Notification,
    #[serde(rename = "kdeconnect.notification.request")]
    NotificationRequest,
    #[serde(rename = "kdeconnect.notification.reply")]
    NotificationReply,
    #[serde(rename = "kdeconnect.notification.action")]
    NotificationAction,
    #[serde(rename = "kdeconnect.share.request")]
    Share,
    #[serde(rename = "kdeconnect.sms.messages")]
    SmsMessages,
    #[serde(rename = "kdeconnect.sms.request")]
    SmsSend,
    #[serde(rename = "kdeconnect.sms.request_conversations")]
    SmsConversations,
    #[serde(rename = "kdeconnect.sms.request_conversation")]
    SmsConversation,
    #[serde(rename = "kdeconnect.telephony")]
    Telephony,
    #[serde(rename = "kdeconnect.telephony.request_mute")]
    MuteRinger,
    #[serde(other)]
    Unknown,
}

impl PacketKind {
    /// Android turns a plugin on only when the packets it sends or reads are in these two lists.
    pub(crate) const INCOMING: [Self; 7] = [
        Self::Battery,
        Self::Clipboard,
        Self::ClipboardConnect,
        Self::Notification,
        Self::Share,
        Self::SmsMessages,
        Self::Telephony,
    ];
    pub(crate) const OUTGOING: [Self; 11] = [
        Self::Clipboard,
        Self::ClipboardConnect,
        Self::Ring,
        Self::NotificationRequest,
        Self::NotificationReply,
        Self::NotificationAction,
        Self::Share,
        Self::SmsSend,
        Self::SmsConversations,
        Self::SmsConversation,
        Self::MuteRinger,
    ];
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Packet {
    #[serde(rename = "type")]
    pub(crate) kind: PacketKind,
    body: Value,
    payload_size: Option<i64>,
    payload_transfer_info: Option<TransferInfo>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
struct TransferInfo {
    port: Option<u16>,
}

/// The binary data that goes with a packet, served by its sender on another port.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Payload {
    /// Also how phones send an empty file.
    Empty,
    Available {
        size: u64,
        port: u16,
    },
    /// The sender does not know how long the data is.
    Unsized,
    /// Data is announced but there is nowhere to get it.
    Unreachable,
}

impl Packet {
    pub(crate) fn parse(line: &[u8]) -> Option<Self> {
        serde_json::from_slice(line).ok()
    }

    /// Reads the body as the type its kind calls for.
    pub(crate) fn into_body<Body: DeserializeOwned>(self) -> Option<Body> {
        serde_json::from_value(self.body).ok()
    }

    pub(crate) fn payload(&self) -> Payload {
        let port = self.payload_transfer_info.and_then(|info| info.port);
        match (self.payload_size, port) {
            (None | Some(0), _) => Payload::Empty,
            (Some(size), Some(port)) => u64::try_from(size)
                .map_or(Payload::Unsized, |size| Payload::Available { size, port }),
            (Some(_), None) => Payload::Unreachable,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingPacket<'a, Body> {
    /// Deprecated, but still expected.
    id: u8,
    #[serde(rename = "type")]
    kind: PacketKind,
    body: &'a Body,
    #[serde(skip_serializing_if = "Option::is_none")]
    payload_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payload_transfer_info: Option<TransferInfo>,
}

/// A packet body without any field.
#[derive(Serialize)]
pub(crate) struct NoFields {}

pub(crate) fn encode(kind: PacketKind, body: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    encode_line(&OutgoingPacket {
        id: 0,
        kind,
        body,
        payload_size: None,
        payload_transfer_info: None,
    })
}

pub(crate) fn encode_with_payload(
    kind: PacketKind,
    body: &impl Serialize,
    size: u64,
    port: u16,
) -> serde_json::Result<Vec<u8>> {
    let transfer = TransferInfo { port: Some(port) };
    encode_line(&OutgoingPacket {
        id: 0,
        kind,
        body,
        payload_size: Some(size),
        payload_transfer_info: Some(transfer),
    })
}

fn encode_line(packet: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(packet)?;
    line.push(b'\n');
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    fn payload(packet: &Value) -> Option<Payload> {
        Packet::parse(packet.to_string().as_bytes()).map(|parsed| parsed.payload())
    }

    #[test]
    fn payload_needs_a_size_and_a_port() {
        let announced = |size: i64, info: Value| {
            payload(
                &json!({"type": "t", "body": {}, "payloadSize": size, "payloadTransferInfo": info}),
            )
        };
        assert_eq!(
            announced(5, json!({"port": 9})),
            Some(Payload::Available { size: 5, port: 9 })
        );
        assert_eq!(announced(-1, json!({"port": 9})), Some(Payload::Unsized));
        assert_eq!(announced(0, json!({})), Some(Payload::Empty));
        assert_eq!(announced(5, json!({})), Some(Payload::Unreachable));
        assert_eq!(announced(5, json!({"port": 65_536})), None);
        assert_eq!(
            payload(&json!({"type": "t", "body": {}})),
            Some(Payload::Empty)
        );
    }

    #[test]
    fn parse_refuses_malformed_packets() {
        let nested = "[".repeat(5000);
        for line in [
            "",
            "\n",
            "[]",
            "{}",
            r#"{"type":1,"body":{}}"#,
            r#"{"type":"t"}"#,
            &nested,
        ] {
            assert!(Packet::parse(line.as_bytes()).is_none(), "{line}");
        }
    }

    #[test]
    fn encoded_packet_is_one_line_with_its_kind() -> serde_json::Result<()> {
        let line = encode(PacketKind::Ring, &json!({"a": "b\nc"}))?;
        assert!(
            line.strip_suffix(b"\n")
                .is_some_and(|json| !json.contains(&b'\n'))
        );
        assert_eq!(
            Packet::parse(&line).map(|packet| packet.kind),
            Some(PacketKind::Ring)
        );
        Ok(())
    }

    fn field_name() -> impl Strategy<Value = String> {
        let known = vec![
            "id",
            "isCancel",
            "title",
            "text",
            "time",
            "actions",
            "conversation",
            "sender",
            "content",
            "messages",
            "addresses",
            "address",
            "date",
            "type",
            "thread_id",
            "_id",
            "body",
            "currentCharge",
            "event",
            "phoneNumber",
            "timestamp",
            "attachments",
            "pair",
            "deviceId",
            "protocolVersion",
            "filename",
        ];
        prop_oneof![
            any::<String>(),
            proptest::sample::select(known).prop_map(str::to_owned)
        ]
    }

    fn json_value() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<i64>().prop_map(Value::from),
            any::<f64>().prop_map(Value::from),
            any::<String>().prop_map(Value::from),
        ];
        leaf.prop_recursive(3, 24, 6, |inner| {
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
                proptest::collection::vec((field_name(), inner), 0..8)
                    .prop_map(|entries| Value::Object(entries.into_iter().collect())),
            ]
        })
    }

    proptest! {
        #[test]
        fn parsing_any_bytes_never_panics(line in proptest::collection::vec(any::<u8>(), 0..512)) {
            if let Some(packet) = Packet::parse(&line) {
                packet.payload();
                crate::feature::read(packet);
            }
        }

        #[test]
        fn reading_any_body_never_panics(
            kind in proptest::sample::select(PacketKind::INCOMING.to_vec()),
            body in json_value(),
        ) {
            let line = encode(kind, &body).map_err(|error| TestCaseError::fail(error.to_string()))?;
            if let Some(packet) = Packet::parse(&line) {
                crate::feature::read(packet);
            }
            crate::greeting::PeerGreeting::parse(&line);
        }
    }
}
