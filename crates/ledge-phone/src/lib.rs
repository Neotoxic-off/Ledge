//! KDE Connect peer of Ledge: talks protocol v8 with one or more Android phones on the local network.
//!
//! [`Service::start`] opens the listeners and returns the service with the [`Event`] channel. Every string of an
//! event comes from the network. Unless its type says otherwise, it has no control or bidirectional character and a
//! bounded length, but it is still untrusted text.

mod command;
mod event;
mod feature;
mod files;
mod greeting;
mod identity;
mod lenient;
mod packet;
mod pairing;
mod service;
mod text;
mod tls;

pub use command::{Command, MessageLimit, PairingCommand, PhoneRequest};
pub use event::{CommandFailure, Event, EventKind, PairingFailure, Trust, UnixMillis};
pub use feature::battery::{BatteryLevel, BatteryStatus, ChargeWarning, Percent, PowerSource};
pub use feature::call::{Call, CallState};
pub use feature::clipboard::PhoneClipboard;
pub use feature::notification::{
    ActionTitle, Alert, ChatMessage, IconHash, Notification, NotificationId, Removal, ReplyId,
};
pub use feature::sms::{
    ContactAddress, Direction, MessageId, ReadState, SimId, TextMessage, ThreadId,
};
pub use files::TransferFailure;
pub use identity::certificate::VerificationKey;
pub use identity::device_id::{DeviceId, InvalidDeviceId};
pub use identity::store::{PairedDevice, Store};
pub use identity::{Identity, IdentityError};
pub use service::config::{Config, FreeSpace, Network, Timing};
pub use service::{Service, StartError};
