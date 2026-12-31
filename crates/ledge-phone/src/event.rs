//! What the service tells the application.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::feature::battery::BatteryStatus;
use crate::feature::call::Call;
use crate::feature::clipboard::PhoneClipboard;
use crate::feature::notification::{IconHash, Notification, NotificationId};
use crate::feature::sms::TextMessage;
use crate::files::TransferFailure;
use crate::identity::certificate::VerificationKey;
use crate::identity::device_id::DeviceId;

/// Milliseconds since 1970, on the clock of the phone.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct UnixMillis(pub i64);

/// Something that happened with one phone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Event {
    pub device: DeviceId,
    pub kind: EventKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// Sent again when the phone reconnects before the old link was seen as lost.
    Connected {
        name: String,
        trust: Trust,
    },
    /// Also ends a pairing in progress.
    Disconnected,
    /// The phone asks to pair. Show the key, then send [`Accept`](crate::PairingCommand::Accept) or
    /// [`Reject`](crate::PairingCommand::Reject).
    PairingRequested(VerificationKey),
    /// The phone was asked to pair. It must show the same key.
    PairingStarted(VerificationKey),
    Paired,
    PairingFailed(PairingFailure),
    /// Either side removed the pairing.
    Unpaired,
    /// The removal of a pairing is active but will be lost at the next start.
    UnpairingNotSaved(io::ErrorKind),
    Battery(BatteryStatus),
    Notification(Notification),
    NotificationRemoved(NotificationId),
    /// Icon of every notification with this hash. The data starts like a PNG but was not decoded.
    NotificationIcon {
        hash: IconHash,
        png: Vec<u8>,
    },
    /// The last message of threads, the messages of one thread, or new messages. Phones send new messages only once
    /// one of the two lists was requested.
    TextMessages(Vec<TextMessage>),
    Clipboard(PhoneClipboard),
    Call(Call),
    /// Sent when a file starts, at most twice a second while it arrives, and once with everything. Two files of the same
    /// name can arrive together.
    FileProgress {
        name: String,
        received: u64,
        size: u64,
    },
    FileReceived(PathBuf),
    FileReceiveFailed {
        name: String,
        failure: TransferFailure,
    },
    FileSent(PathBuf),
    FileSendFailed {
        path: PathBuf,
        failure: TransferFailure,
    },
    CommandFailed(CommandFailure),
}

/// Whether the user accepted this phone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trust {
    Paired,
    Unpaired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairingFailure {
    TimedOut,
    /// The phone refused or gave up.
    RefusedByPhone,
    /// This side refused or gave up.
    Cancelled,
    /// The clocks of the two devices differ by more than 30 minutes.
    ClockSkew,
    /// The pairing could not be saved, so it was refused.
    NotSaved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CommandFailure {
    #[error("the phone is not connected")]
    NotConnected,
    #[error("the phone is not paired")]
    NotPaired,
    #[error("the phone is already paired or being paired")]
    AlreadyPairing,
    #[error("there is no pairing request with this key")]
    NoSuchRequest,
    #[error("the connection broke")]
    NotSent,
}
