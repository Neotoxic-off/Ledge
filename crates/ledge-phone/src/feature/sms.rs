//! Text messages of the phone.

use serde::{Deserialize, Serialize};

use super::{MAX_LINE_CHARS, MAX_TEXT_CHARS};
use crate::event::{EventKind, UnixMillis};
use crate::text::{clean, clean_line};

const MAX_ADDRESSES: usize = 100;
/// `Telephony.TextBasedSmsColumns.MESSAGE_TYPE_INBOX` of Android.
const INBOX: i64 = 1;
const READ: i64 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
pub struct MessageId(pub i64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct ThreadId(pub i64);

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct SimId(pub i64);

/// A phone number, sometimes an e-mail address.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct ContactAddress(pub String);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Received,
    Sent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadState {
    Read,
    Unread,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextMessage {
    pub id: MessageId,
    pub thread: ThreadId,
    /// The other people of the thread. The first one wrote the message when it was received.
    pub contacts: Vec<ContactAddress>,
    pub body: String,
    pub date: UnixMillis,
    pub direction: Direction,
    pub state: ReadState,
    pub sim: Option<SimId>,
    pub attachment_count: usize,
}

#[derive(Deserialize)]
pub(super) struct MessagesBody {
    messages: Vec<MessageBody>,
}

#[derive(Deserialize)]
struct MessageBody {
    #[serde(rename = "_id")]
    id: MessageId,
    thread_id: ThreadId,
    addresses: Vec<AddressBody>,
    body: Option<String>,
    date: UnixMillis,
    #[serde(rename = "type")]
    folder: i64,
    read: Option<i64>,
    sub_id: Option<SimId>,
    attachments: Option<Vec<AttachmentBody>>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct AddressBody {
    pub(super) address: ContactAddress,
}

/// Attachments are only counted.
#[derive(Deserialize)]
struct AttachmentBody {}

impl From<MessageBody> for TextMessage {
    fn from(message: MessageBody) -> Self {
        let contacts = message.addresses.into_iter().take(MAX_ADDRESSES);
        Self {
            id: message.id,
            thread: message.thread_id,
            contacts: contacts.map(|body| cleaned(&body.address)).collect(),
            body: clean(&message.body.unwrap_or_default(), MAX_TEXT_CHARS),
            date: message.date,
            direction: if message.folder == INBOX {
                Direction::Received
            } else {
                Direction::Sent
            },
            state: if message.read == Some(READ) {
                ReadState::Read
            } else {
                ReadState::Unread
            },
            sim: message.sub_id.filter(|sim| sim.0 >= 0),
            attachment_count: message
                .attachments
                .map_or(0, |attachments| attachments.len()),
        }
    }
}

fn cleaned(address: &ContactAddress) -> ContactAddress {
    ContactAddress(clean_line(&address.0, MAX_LINE_CHARS))
}

pub(super) fn read(body: MessagesBody) -> EventKind {
    EventKind::TextMessages(body.messages.into_iter().map(TextMessage::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;
    use serde_json::json;

    #[test]
    fn text_message_keeps_every_field_android_sends() {
        let body = json!({ "version": 2, "messages": [{
            "_id": 3, "thread_id": 7, "addresses": [{ "address": "+33\u{202C}1" }], "body": "hi", "date": 9,
            "type": 1, "read": 0, "sub_id": -1, "event": 1, "attachments": [{ "part_id": 1 }],
        }]});
        let expected = TextMessage {
            id: MessageId(3),
            thread: ThreadId(7),
            contacts: vec![ContactAddress("+331".into())],
            body: "hi".into(),
            date: UnixMillis(9),
            direction: Direction::Received,
            state: ReadState::Unread,
            sim: None,
            attachment_count: 1,
        };
        let event = super::super::read_json(PacketKind::SmsMessages, &body);
        assert_eq!(event, Some(EventKind::TextMessages(vec![expected])));
    }
}
