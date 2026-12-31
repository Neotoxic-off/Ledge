//! Text copied on the phone.

use serde::Deserialize;

use crate::event::{EventKind, UnixMillis};
use crate::lenient::Integer;
use crate::text::clean;

const MAX_CLIPBOARD_CHARS: usize = 1024 * 1024;

/// Text is cut after a million characters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhoneClipboard {
    /// The user just copied this.
    Copied(String),
    /// The clipboard when the phone connected. Ignore it when the local one is newer.
    AtConnection { text: String, copied_at: UnixMillis },
}

#[derive(Deserialize)]
pub(super) struct ClipboardBody {
    content: String,
    timestamp: Option<Integer>,
}

pub(super) fn read_change(body: &ClipboardBody) -> EventKind {
    EventKind::Clipboard(PhoneClipboard::Copied(clean(
        &body.content,
        MAX_CLIPBOARD_CHARS,
    )))
}

/// Ignores a clipboard of unknown age, whose timestamp is zero.
pub(super) fn read_at_connection(body: &ClipboardBody) -> Option<EventKind> {
    let copied_at = body
        .timestamp
        .filter(|time| time.0 > 0)
        .map(|time| UnixMillis(time.0))?;
    let text = clean(&body.content, MAX_CLIPBOARD_CHARS);
    Some(EventKind::Clipboard(PhoneClipboard::AtConnection {
        text,
        copied_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;
    use serde_json::json;

    #[test]
    fn clipboard_at_connection_needs_an_age() {
        let read = |timestamp: i64| {
            let body = json!({ "content": "a", "timestamp": timestamp });
            super::super::read_json(PacketKind::ClipboardConnect, &body)
        };
        let known = PhoneClipboard::AtConnection {
            text: "a".into(),
            copied_at: UnixMillis(5),
        };
        assert_eq!(read(5), Some(EventKind::Clipboard(known)));
        assert_eq!(read(0), None);
    }
}
