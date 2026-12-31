//! What the application asks from the service.

use std::path::PathBuf;

use serde::Serialize;

use crate::event::UnixMillis;
use crate::feature::notification::{ActionTitle, NotificationId, ReplyId};
use crate::feature::sms::{ContactAddress, SimId, ThreadId};
use crate::identity::certificate::VerificationKey;

/// An order about one phone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Pairing(PairingCommand),
    Request(PhoneRequest),
    /// Files are sent one at a time, in order.
    SendFile(PathBuf),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PairingCommand {
    /// Asks the phone, which shows a prompt.
    Start,
    /// Carries the key the user saw, so a request that replaced that one is not accepted by mistake.
    Accept(VerificationKey),
    /// Refuses the request of the phone, or gives up on ours.
    Reject,
    /// Works while the phone is away too.
    Unpair,
}

/// How many messages a phone may send back.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct MessageLimit(pub u32);

/// Something a paired phone can do. The protocol has no way to mark a text message as read; the notification of a
/// messaging application often has an action for it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhoneRequest {
    DismissNotification(NotificationId),
    ReplyToNotification {
        reply_id: ReplyId,
        message: String,
    },
    RunNotificationAction {
        id: NotificationId,
        action: ActionTitle,
    },
    /// Asks for the last message of every thread.
    ListThreads,
    /// Asks for the messages older than `before`, or for the last ones.
    ListMessages {
        thread: ThreadId,
        before: Option<UnixMillis>,
        limit: MessageLimit,
    },
    /// Uses the default SIM card when `sim` is `None`.
    SendTextMessage {
        recipients: Vec<ContactAddress>,
        body: String,
        sim: Option<SimId>,
    },
    SetClipboard(String),
    Ring,
    MuteRinger,
}
