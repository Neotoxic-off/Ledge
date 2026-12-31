//! Reads what `Shell_NotifyIcon` sends to the taskbar.
//!
//! The layout is not documented but has not changed since Windows XP: a signature, the message, then a
//! `NOTIFYICONDATAW` whose handles always take 32 bits. Everything here comes from other programs, so
//! each field is read with a check of its bounds.

use super::TrayKey;
use crate::windows_list::WindowId;

const SIGNATURE: u32 = 0x3475_3423;
const FLAG_CALLBACK: u32 = 0x01;
const FLAG_ICON: u32 = 0x02;
const FLAG_TIP: u32 = 0x04;
const FLAG_STATE: u32 = 0x08;
const FLAG_GUID: u32 = 0x20;
const STATE_HIDDEN: u32 = 0x01;
const TIP_UNITS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Add,
    Modify,
    Delete,
    SetVersion(u32),
}

/// A field is `None` when the program did not give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub verb: Verb,
    pub key: TrayKey,
    pub owner: WindowId,
    pub id: u32,
    pub callback: Option<u32>,
    /// The handle of the icon, zero for none.
    pub icon: Option<u32>,
    pub tip: Option<String>,
    pub is_hidden: Option<bool>,
}

/// `None` for anything that is not about the content of an icon.
pub fn parse(bytes: &[u8]) -> Option<Message> {
    if number(bytes, 0)? != SIGNATURE {
        return None;
    }
    let verb = match number(bytes, 4)? {
        0 => Verb::Add,
        1 => Verb::Modify,
        2 => Verb::Delete,
        4 => Verb::SetVersion(number(bytes, 808)?),
        _ => return None,
    };
    let owner = WindowId::from_number(number(bytes, 12)?);
    let id = number(bytes, 16)?;
    let flags = number(bytes, 20)?;
    let given = |flag| flags & flag != 0;
    let key = if given(FLAG_GUID) {
        TrayKey::Guid(guid(bytes)?)
    } else {
        TrayKey::Window { owner, id }
    };
    let state = given(FLAG_STATE)
        .then(|| Some((number(bytes, 288)?, number(bytes, 292)?)))
        .flatten();
    Some(Message {
        verb,
        key,
        owner,
        id,
        callback: given(FLAG_CALLBACK).then(|| number(bytes, 24)).flatten(),
        icon: given(FLAG_ICON).then(|| number(bytes, 28)).flatten(),
        tip: given(FLAG_TIP).then(|| text(bytes, 32, TIP_UNITS)),
        is_hidden: state
            .filter(|(_, mask)| mask & STATE_HIDDEN != 0)
            .map(|(value, _)| value & STATE_HIDDEN != 0),
    })
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    field.try_into().ok().map(u32::from_le_bytes)
}

fn guid(bytes: &[u8]) -> Option<u128> {
    let field = bytes.get(944..960)?;
    field.try_into().ok().map(u128::from_le_bytes)
}

/// Stops at the first zero, or at the end of the data.
fn text(bytes: &[u8], at: usize, units: usize) -> String {
    let field = bytes.get(at..).unwrap_or_default();
    let units: Vec<u16> = field
        .as_chunks::<2>()
        .0
        .iter()
        .take(units)
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Data as Windows sends them, with the given numbers at the given places.
    pub(in super::super) fn data(verb: u32, fields: &[(usize, u32)]) -> Vec<u8> {
        let mut bytes = vec![0_u8; 968];
        for &(at, value) in [(0, SIGNATURE), (4, verb)].iter().chain(fields) {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn only_the_announced_fields_are_read() {
        let flags = FLAG_CALLBACK | FLAG_TIP;
        let mut bytes = data(0, &[(12, 77), (16, 5), (20, flags), (24, 1025), (28, 9)]);
        bytes[32..36].copy_from_slice(&[b'H', 0, b'i', 0]);
        let owner = WindowId::from_number(77);
        let expected = Message {
            verb: Verb::Add,
            key: TrayKey::Window { owner, id: 5 },
            owner,
            id: 5,
            callback: Some(1025),
            icon: None,
            tip: Some("Hi".to_owned()),
            is_hidden: None,
        };
        assert_eq!(parse(&bytes), Some(expected));
    }

    #[test]
    fn hidden_state_needs_its_mask() {
        let hidden = |mask| {
            let bytes = data(1, &[(20, FLAG_STATE), (288, 1), (292, mask)]);
            parse(&bytes).and_then(|message| message.is_hidden)
        };
        assert_eq!(hidden(STATE_HIDDEN), Some(true));
        assert_eq!(hidden(0), None);
    }

    #[test]
    fn damaged_data_is_refused() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&data(0, &[(0, 1)])), None);
        assert_eq!(parse(&data(0, &[])[..18]), None);
        assert_eq!(parse(&data(4, &[])[..100]), None);
        assert_eq!(parse(&data(9, &[])), None);
    }
}
