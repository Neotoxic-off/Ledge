//! What clients ask for, posted to the window so that it arrives between two events.

use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP, WM_CHAR},
    },
    core::Result,
};

use super::node::NodeId;
use crate::surface::{Input, Key, KeyPress};

pub(crate) const WM_ASSIST: u32 = WM_APP + 2;
/// Windows keeps at most 10 000 messages for a thread.
const MAX_TYPED: usize = 4000;

const LISTEN: u16 = 0;
const FOCUS: u16 = 1;
const USE: u16 = 2;
const SET: u16 = 3;
const SELECT_ALL: u16 = 4;
const DELETE: u16 = 5;
const NEW_LINE: u16 = 6;

/// What a client asks of a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Assist {
    /// A client started to read this surface, which has published nothing yet.
    Listen,
    /// Give the keyboard to a node.
    Focus(NodeId),
    /// The same as a click.
    Use(NodeId),
    /// Put a slider at a value from 0 to 1.
    Set(NodeId, f64),
}

pub(super) fn post(window: HWND, assist: Assist) -> Result<()> {
    match assist {
        Assist::Listen => send(window, LISTEN, NodeId(0), 0),
        Assist::Focus(id) => send(window, FOCUS, id, 0),
        Assist::Use(id) => send(window, USE, id, 0),
        Assist::Set(id, value) => send(window, SET, id, value.to_bits().cast_signed()),
    }
}

/// Replaces the text of a field, as if the user selected it and typed another one.
pub(super) fn post_text(window: HWND, id: NodeId, text: &str) -> Result<()> {
    if text.encode_utf16().count() > MAX_TYPED {
        return Err(E_INVALIDARG.into());
    }
    post(window, Assist::Focus(id))?;
    send(window, SELECT_ALL, id, 0)?;
    send(window, DELETE, id, 0)?;
    for character in text.chars() {
        if character == '\n' {
            send(window, NEW_LINE, id, 0)?;
            continue;
        }
        for unit in character.encode_utf16(&mut [0; 2]) {
            // SAFETY: the message carries no pointer; a closed window makes the call fail.
            unsafe { PostMessageW(Some(window), WM_CHAR, WPARAM(usize::from(*unit)), LPARAM(0)) }?;
        }
    }
    Ok(())
}

/// Ledge runs on 64-bit Windows only: the kind and the node share one parameter.
fn send(window: HWND, kind: u16, id: NodeId, value: i64) -> Result<()> {
    let packed = (u64::from(id.0) << 16) | u64::from(kind);
    let wparam = WPARAM(usize::from_ne_bytes(packed.to_ne_bytes()));
    let lparam = LPARAM(isize::from_ne_bytes(value.to_ne_bytes()));
    // SAFETY: the message carries no pointer; a closed window makes the call fail.
    unsafe { PostMessageW(Some(window), WM_ASSIST, wparam, lparam) }
}

/// Turns the message back into an input. Any program of the user may send one, like a click, so
/// nothing in it is trusted: an unknown node is ignored later.
pub(crate) fn decode(wparam: WPARAM, lparam: LPARAM) -> Option<Input> {
    let packed = u64::from_ne_bytes(wparam.0.to_ne_bytes());
    let kind = u16::try_from(packed & 0xFFFF).ok()?;
    let id = NodeId(u32::try_from(packed >> 16).ok()?);
    let value = f64::from_ne_bytes(lparam.0.to_ne_bytes());
    let press = |key, has_control| {
        Input::Key(KeyPress {
            key,
            has_control,
            has_shift: false,
            has_alt: false,
        })
    };
    Some(match kind {
        LISTEN => Input::Assist(Assist::Listen),
        FOCUS => Input::Assist(Assist::Focus(id)),
        USE => Input::Assist(Assist::Use(id)),
        SET if (0.0..=1.0).contains(&value) => Input::Assist(Assist::Set(id, value)),
        SELECT_ALL => press(Key::Character('A'), true),
        DELETE => press(Key::Delete, false),
        NEW_LINE => press(Key::Enter, false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u16, id: u32, value: f64) -> Option<Input> {
        let packed = (u64::from(id) << 16) | u64::from(kind);
        decode(
            WPARAM(usize::from_ne_bytes(packed.to_ne_bytes())),
            LPARAM(isize::from_ne_bytes(value.to_ne_bytes())),
        )
    }

    #[test]
    fn a_message_keeps_its_node_and_its_value() {
        let id = NodeId(u32::MAX);
        let used = Input::Assist(Assist::Use(id));
        assert_eq!(message(USE, u32::MAX, 0.0), Some(used));
        let set = Input::Assist(Assist::Set(id, 0.25));
        assert_eq!(message(SET, u32::MAX, 0.25), Some(set));
    }

    #[test]
    fn a_forged_message_is_ignored() {
        assert_eq!(message(SET, 1, 1.5), None);
        assert_eq!(message(SET, 1, f64::NAN), None);
        assert_eq!(message(99, 1, 0.0), None);
    }
}
