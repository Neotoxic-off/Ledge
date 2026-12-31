//! The parts of a FETCH answer that Ledge asks for.

use imap_proto::AttributeValue;

use super::ReadState;

pub(super) struct Fetched<'a> {
    pub(super) uid: u32,
    pub(super) state: ReadState,
    /// Marked for deletion, by a server without a trash folder or by another program.
    pub(super) is_deleted: bool,
    pub(super) content: &'a [u8],
}

impl<'a> Fetched<'a> {
    /// `None` for a flag change that the server announces by itself.
    pub(super) fn from_attributes(attributes: &'a [AttributeValue<'_>]) -> Option<Self> {
        let mut uid = None;
        let mut content = None;
        let mut flags: &[_] = &[];
        for attribute in attributes {
            match attribute {
                AttributeValue::Uid(value) => uid = Some(*value),
                AttributeValue::Flags(value) => flags = value,
                AttributeValue::BodySection { data, .. } => {
                    content = Some(data.as_deref().unwrap_or_default());
                }
                _ => {}
            }
        }
        let has_flag = |name: &str| flags.iter().any(|flag| flag.eq_ignore_ascii_case(name));
        Some(Self {
            uid: uid?,
            state: if has_flag("\\Seen") {
                ReadState::Read
            } else {
                ReadState::Unread
            },
            is_deleted: has_flag("\\Deleted"),
            content: content?,
        })
    }
}
