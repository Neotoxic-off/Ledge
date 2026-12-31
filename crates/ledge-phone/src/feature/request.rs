//! The packets that carry the requests of the user to a phone.

use serde::Serialize;

use super::notification::{ActionTitle, NotificationId, ReplyId};
use super::sms::{AddressBody, ContactAddress, SimId, ThreadId};
use crate::command::{MessageLimit, PhoneRequest};
use crate::event::UnixMillis;
use crate::packet::{NoFields, PacketKind, encode};

const SMS_FORMAT: u8 = 2;

#[derive(Serialize)]
struct Resync {
    request: bool,
}

#[derive(Serialize)]
struct Dismissal<'a> {
    cancel: &'a NotificationId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reply<'a> {
    request_reply_id: &'a ReplyId,
    message: &'a str,
}

#[derive(Serialize)]
struct Action<'a> {
    key: &'a NotificationId,
    action: &'a ActionTitle,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MessageQuery {
    #[serde(rename = "threadID")]
    thread: ThreadId,
    #[serde(skip_serializing_if = "Option::is_none")]
    range_start_timestamp: Option<UnixMillis>,
    number_to_request: MessageLimit,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NewTextMessage<'a> {
    version: u8,
    addresses: Vec<AddressBody>,
    message_body: &'a str,
    #[serde(rename = "subID", skip_serializing_if = "Option::is_none")]
    sim: Option<SimId>,
}

#[derive(Serialize)]
struct NewClipboard<'a> {
    content: &'a str,
}

/// Asks for the notifications the phone already shows, which it sends only on request.
pub(crate) fn encode_resync() -> serde_json::Result<Vec<u8>> {
    encode(PacketKind::NotificationRequest, &Resync { request: true })
}

pub(crate) fn encode_request(request: &PhoneRequest) -> serde_json::Result<Vec<u8>> {
    match request {
        PhoneRequest::DismissNotification(id) => {
            encode(PacketKind::NotificationRequest, &Dismissal { cancel: id })
        }
        PhoneRequest::ReplyToNotification { reply_id, message } => encode(
            PacketKind::NotificationReply,
            &Reply {
                request_reply_id: reply_id,
                message,
            },
        ),
        PhoneRequest::RunNotificationAction { id, action } => {
            encode(PacketKind::NotificationAction, &Action { key: id, action })
        }
        PhoneRequest::ListThreads => encode(PacketKind::SmsConversations, &NoFields {}),
        PhoneRequest::ListMessages {
            thread,
            before,
            limit,
        } => {
            let query = MessageQuery {
                thread: *thread,
                range_start_timestamp: *before,
                number_to_request: *limit,
            };
            encode(PacketKind::SmsConversation, &query)
        }
        PhoneRequest::SendTextMessage {
            recipients,
            body,
            sim,
        } => encode_text_message(recipients, body, *sim),
        PhoneRequest::SetClipboard(text) => {
            encode(PacketKind::Clipboard, &NewClipboard { content: text })
        }
        PhoneRequest::Ring => encode(PacketKind::Ring, &NoFields {}),
        PhoneRequest::MuteRinger => encode(PacketKind::MuteRinger, &NoFields {}),
    }
}

fn encode_text_message(
    recipients: &[ContactAddress],
    body: &str,
    sim: Option<SimId>,
) -> serde_json::Result<Vec<u8>> {
    let addresses = recipients
        .iter()
        .cloned()
        .map(|address| AddressBody { address })
        .collect();
    encode(
        PacketKind::SmsSend,
        &NewTextMessage {
            version: SMS_FORMAT,
            addresses,
            message_body: body,
            sim,
        },
    )
}
