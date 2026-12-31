//! What the inbox gives to its callers.

use crate::{PlainText, UnixTime};

/// Names a message until the server renumbers the inbox, which gives [`crate::Error::StaleMessage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MessageId {
    pub(super) uid_validity: u32,
    pub(super) uid: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageCount(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadState {
    Unread,
    Read,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSummary {
    pub id: MessageId,
    pub sender_name: PlainText,
    pub sender_address: PlainText,
    pub subject: PlainText,
    /// As the sender wrote it, so it can be wrong.
    pub date: Option<UnixTime>,
    pub state: ReadState,
}

/// Which part of the inbox to list, counted from the newest message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub skip: MessageCount,
    /// At most 100 are given.
    pub count: MessageCount,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// Newest first.
    pub messages: Vec<MailSummary>,
    /// Size of the whole inbox.
    pub total: MessageCount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completeness {
    Whole,
    /// The mail is larger than what Ledge downloads.
    Truncated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub summary: MailSummary,
    /// Converted from HTML when the mail has nothing else.
    pub text: PlainText,
    pub completeness: Completeness,
}
