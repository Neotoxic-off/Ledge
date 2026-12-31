//! Finds the trash folder.

use imap_proto::{MailboxDatum, MailboxListData, NameAttribute, Response};

use super::session::{Session, Transport};
use crate::Result;

/// Used when the server does not mark its trash folder as RFC 6154 asks.
const USUAL_NAMES: [&str; 4] = ["Trash", "Deleted Messages", "Deleted Items", "Bin"];

/// The quoted name of the trash folder, if there is one.
pub(super) fn find<S: Transport>(session: &mut Session<S>) -> Result<Option<String>> {
    let mut marked = None;
    let mut named = None;
    session.query("LIST \"\" \"*\"", |response| {
        let Response::MailboxData(MailboxDatum::List(folder)) = response else {
            return;
        };
        if !is_usable(folder) {
            return;
        }
        if folder.name_attributes.contains(&NameAttribute::Trash) {
            marked = Some(format!("\"{}\"", folder.name));
        } else if has_usual_name(folder) {
            named = Some(format!("\"{}\"", folder.name));
        }
    })?;
    Ok(marked.or(named))
}

/// `imap-proto` keeps the escapes of quoted names, so a name goes back as it came, if that is safe.
fn is_usable(folder: &MailboxListData<'_>) -> bool {
    let name = &folder.name;
    let is_safe = name
        .bytes()
        .all(|byte| matches!(byte, b' '..=b'~') && byte != b'"')
        && !name.replace("\\\\", "").contains('\\');
    is_safe && !folder.name_attributes.contains(&NameAttribute::NoSelect)
}

fn has_usual_name(folder: &MailboxListData<'_>) -> bool {
    let last_part = folder
        .delimiter
        .as_deref()
        .and_then(|delimiter| folder.name.rsplit(delimiter).next())
        .unwrap_or(&folder.name);
    USUAL_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(last_part))
}
