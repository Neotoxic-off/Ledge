//! Turns raw mail into capped plain text.

use mail_parser::{Message, MessageParser};

use super::{Completeness, Mail, MailSummary, MessageId, ReadState, framing::MAX_LITERAL_BYTES};
use crate::{PlainText, UnixTime};

const MAX_DEPTH: usize = 16;
const MAX_PARTS: usize = 200;
const MAX_HEADERS: usize = 1_000;
const MAX_HEADER_BYTES: usize = 256 * 1024;
const MAX_HEADER_VALUES: usize = 5_000;
const MAX_ENCODED_NESTING: usize = 1;

fn parser() -> MessageParser {
    MessageParser::new()
        .max_depth(MAX_DEPTH)
        .max_parts(MAX_PARTS)
        .max_headers(MAX_HEADERS)
        .max_header_size(MAX_HEADER_BYTES)
        .max_header_values(MAX_HEADER_VALUES)
        .max_encoded_nesting(MAX_ENCODED_NESTING)
}

pub(super) fn parse_summary(id: MessageId, state: ReadState, headers: &[u8]) -> MailSummary {
    summarize(id, state, parser().parse_headers(headers).as_ref())
}

pub(super) fn parse_mail(id: MessageId, state: ReadState, raw: &[u8]) -> Mail {
    let message = parser().parse(raw);
    let bodies: Vec<_> = message.iter().flat_map(Message::text_bodies).collect();
    Mail {
        summary: summarize(id, state, message.as_ref()),
        text: PlainText::body(&bodies.join("\n")),
        completeness: if raw.len() < MAX_LITERAL_BYTES {
            Completeness::Whole
        } else {
            Completeness::Truncated
        },
    }
}

/// A mail without readable headers still gets a line in the list.
fn summarize(id: MessageId, state: ReadState, message: Option<&Message<'_>>) -> MailSummary {
    let sender = message
        .and_then(Message::from)
        .and_then(|from| from.first());
    let line = |text: Option<&str>| PlainText::line(text.unwrap_or_default());
    MailSummary {
        id,
        sender_name: line(sender.and_then(|sender| sender.name())),
        sender_address: line(sender.and_then(|sender| sender.address())),
        subject: line(message.and_then(|message| message.subject())),
        date: message
            .and_then(Message::date)
            .map(|date| UnixTime(date.to_timestamp())),
        state,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{parse_mail, parse_summary};
    use crate::{
        UnixTime,
        imap::{MessageId, ReadState},
    };

    const ID: MessageId = MessageId {
        uid_validity: 1,
        uid: 1,
    };

    fn text_of(raw: &str) -> String {
        let mail = parse_mail(ID, ReadState::Read, raw.as_bytes());
        mail.text.as_str().to_owned()
    }

    #[test]
    fn summary_decodes_and_cleans_the_headers() {
        let raw = "From: =?utf-8?Q?Ren=C3=A9e=E2=80=AE?= <r@example.com>\r\n\
                   Subject: =?utf-8?B?w6k=?= ok\r\n\
                   Date: Thu, 01 Jan 1970 01:00:00 +0000\r\n\r\n";
        let summary = parse_summary(ID, ReadState::Unread, raw.as_bytes());
        assert_eq!(summary.sender_name.as_str(), "Renée");
        assert_eq!(summary.sender_address.as_str(), "r@example.com");
        assert_eq!(summary.subject.as_str(), "é ok");
        assert_eq!(summary.date, Some(UnixTime(3_600)));
        assert_eq!(summary.state, ReadState::Unread);
    }

    #[test]
    fn html_mail_becomes_plain_text() {
        let raw = "Content-Type: text/html; charset=utf-8\r\n\r\n\
                   <head><style>p{}</style></head><p>Hi &amp; bye</p><script>alert(1)</script>\
                   <img src=\"https://example.com/pixel\">";
        assert_eq!(text_of(raw), "Hi & bye");
    }

    #[test]
    fn plain_text_wins_over_html() {
        let raw = "Content-Type: multipart/alternative; boundary=b\r\n\r\n\
                   --b\r\nContent-Type: text/plain\r\n\r\nplain\r\n\
                   --b\r\nContent-Type: text/html\r\n\r\n<p>html</p>\r\n--b--\r\n";
        assert_eq!(text_of(raw), "plain");
    }

    #[test]
    fn hostile_nesting_and_header_floods_are_survived() {
        let nested = "Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n".repeat(20_000);
        let headers = format!("{}\r\nbody", "X-A: b\r\n".repeat(200_000));
        assert!(text_of(&nested).len() <= nested.len());
        assert_eq!(text_of(&headers), "body");
    }

    proptest! {
        #[test]
        fn garbage_never_panics(
            raw in r"((From|Date|Subject|Content-Type|Content-Transfer-Encoding): |multipart/mixed; boundary=b|text/html|base64|--b|=\?utf-8\?B\?|<[a-z]{1,4}|\r\n|.){0,40}",
        ) {
            let has_bidi_control = text_of(&raw).contains('\u{202E}');
            prop_assert!(!has_bidi_control);
        }
    }
}
