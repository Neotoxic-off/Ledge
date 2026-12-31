//! Notifications of the phone.

use serde::{Deserialize, Serialize};

use super::{MAX_LINE_CHARS, MAX_TEXT_CHARS};
use crate::event::{EventKind, UnixMillis};
use crate::lenient::{Flag, Integer};
use crate::text::{clean, clean_line};

const MAX_ID_BYTES: usize = 1024;
const MD5_HEX_LENGTH: usize = 32;
const MAX_ACTIONS: usize = 10;
const MAX_CHAT_MESSAGES: usize = 50;

/// Declares a text that must go back to the phone unchanged, so it is refused rather than cleaned.
macro_rules! verbatim_text {
    ($(#[$doc:meta])* $name:ident, $is_valid:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
        pub struct $name(String);

        impl $name {
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            fn new(raw: String) -> Option<Self> {
                let is_valid: fn(&str) -> bool = $is_valid;
                is_valid(&raw).then_some(Self(raw))
            }
        }
    };
}

verbatim_text!(
    /// Identifies a notification on its phone. It may hold any character: never display it.
    NotificationId,
    is_bounded_id
);
verbatim_text!(
    /// Identifies a notification that accepts a reply. It may hold any character: never display it.
    ReplyId,
    is_bounded_id
);
verbatim_text!(
    /// Title of a button of a notification, safe to display.
    ActionTitle,
    |raw| !raw.is_empty() && clean_line(raw, MAX_LINE_CHARS) == raw
);
verbatim_text!(
    /// Hexadecimal MD5 of an icon, to be used as a cache key only.
    IconHash,
    |raw| raw.len() == MD5_HEX_LENGTH && raw.bytes().all(|byte| byte.is_ascii_hexdigit())
);

fn is_bounded_id(raw: &str) -> bool {
    (1..=MAX_ID_BYTES).contains(&raw.len())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Alert {
    New,
    /// The notification already existed or must not alert.
    Silent,
}

/// Whether the phone lets the user clear the notification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Removal {
    Allowed,
    Refused,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatMessage {
    pub sender: String,
    pub text: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notification {
    pub id: NotificationId,
    pub application: String,
    pub title: String,
    pub text: String,
    /// Name of the group conversation.
    pub group: Option<String>,
    pub posted_at: Option<UnixMillis>,
    pub alert: Alert,
    pub removal: Removal,
    /// Set when the notification accepts a reply.
    pub reply_id: Option<ReplyId>,
    pub actions: Vec<ActionTitle>,
    pub conversation: Vec<ChatMessage>,
    pub icon: Option<IconHash>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NotificationBody {
    id: String,
    is_cancel: Option<Flag>,
    app_name: Option<String>,
    title: Option<String>,
    text: Option<String>,
    /// Title and text in one string, all that old phones send.
    ticker: Option<String>,
    group_name: Option<String>,
    time: Option<Integer>,
    silent: Option<Flag>,
    is_clearable: Option<Flag>,
    request_reply_id: Option<String>,
    actions: Option<Vec<String>>,
    conversation: Option<Vec<ChatMessageBody>>,
    payload_hash: Option<String>,
}

#[derive(Deserialize)]
struct ChatMessageBody {
    sender: Option<String>,
    content: Option<String>,
}

impl From<ChatMessageBody> for ChatMessage {
    fn from(body: ChatMessageBody) -> Self {
        Self {
            sender: line(body.sender),
            text: clean(&body.content.unwrap_or_default(), MAX_TEXT_CHARS),
        }
    }
}

fn line(raw: Option<String>) -> String {
    clean_line(&raw.unwrap_or_default(), MAX_LINE_CHARS)
}

fn read_actions(titles: Option<Vec<String>>) -> Vec<ActionTitle> {
    titles
        .unwrap_or_default()
        .into_iter()
        .filter_map(ActionTitle::new)
        .take(MAX_ACTIONS)
        .collect()
}

fn read_conversation(messages: Option<Vec<ChatMessageBody>>) -> Vec<ChatMessage> {
    messages
        .unwrap_or_default()
        .into_iter()
        .take(MAX_CHAT_MESSAGES)
        .map(ChatMessage::from)
        .collect()
}

/// Ignores a notification without a usable id.
pub(super) fn read(body: NotificationBody) -> Option<EventKind> {
    let id = NotificationId::new(body.id)?;
    if Flag::is_set(body.is_cancel) {
        return Some(EventKind::NotificationRemoved(id));
    }
    Some(EventKind::Notification(Notification {
        id,
        application: line(body.app_name),
        title: line(body.title),
        text: clean(
            &body.text.or(body.ticker).unwrap_or_default(),
            MAX_TEXT_CHARS,
        ),
        group: body
            .group_name
            .map(|group| clean_line(&group, MAX_LINE_CHARS)),
        posted_at: body.time.map(|time| UnixMillis(time.0)),
        alert: if Flag::is_set(body.silent) {
            Alert::Silent
        } else {
            Alert::New
        },
        removal: if Flag::is_set(body.is_clearable) {
            Removal::Allowed
        } else {
            Removal::Refused
        },
        reply_id: body.request_reply_id.and_then(ReplyId::new),
        actions: read_actions(body.actions),
        conversation: read_conversation(body.conversation),
        icon: body.payload_hash.and_then(IconHash::new),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;
    use serde_json::{Value, json};

    fn read(body: &Value) -> Option<Notification> {
        match super::super::read_json(PacketKind::Notification, body)? {
            EventKind::Notification(notification) => Some(notification),
            _ => None,
        }
    }

    #[test]
    fn notification_text_is_cleaned_and_capped() {
        let body = json!({
            "id": "0|app|1", "appName": "Chat\u{202E}", "title": "a\nb", "ticker": "x".repeat(20_000),
            "actions": ["Mark as read", "bad\u{7}", ""], "payloadHash": "../../etc", "time": "12",
        });
        let expected = Notification {
            id: NotificationId("0|app|1".into()),
            application: "Chat".into(),
            title: "a b".into(),
            text: "x".repeat(MAX_TEXT_CHARS),
            group: None,
            posted_at: Some(UnixMillis(12)),
            alert: Alert::New,
            removal: Removal::Refused,
            reply_id: None,
            actions: vec![ActionTitle("Mark as read".into())],
            conversation: vec![],
            icon: None,
        };
        assert_eq!(read(&body), Some(expected));
    }

    #[test]
    fn notification_without_usable_id_is_ignored() {
        assert_eq!(read(&json!({ "title": "a" })), None);
        assert_eq!(read(&json!({ "id": "" })), None);
        assert_eq!(read(&json!({ "id": "a".repeat(MAX_ID_BYTES + 1) })), None);
    }
}
