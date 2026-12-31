//! Tells a program that its icon was clicked, as the taskbar does.

use windows::Win32::{
    Foundation::{LPARAM, POINT, WPARAM},
    UI::{
        Shell::NIN_SELECT,
        WindowsAndMessaging::{
            AllowSetForegroundWindow, GetCursorPos, SendNotifyMessageW, WM_CONTEXTMENU,
            WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
            WM_RBUTTONDOWN, WM_RBUTTONUP,
        },
    },
};

use super::table::Target;
use crate::{Result, windows_list::process_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayButton {
    Left,
    /// The second click of a double click.
    Double,
    Middle,
    Right,
}

pub fn send(target: Target, button: TrayButton) -> Result<()> {
    // Without this right, the menu of the program would open behind the other windows.
    // SAFETY: takes no pointer. It fails when Ledge itself has no such right to give.
    let _allowed = unsafe { AllowSetForegroundWindow(process_of(target.owner.handle()).0) };
    let mut pointer = POINT::default();
    // SAFETY: `pointer` outlives the call, which only writes to it.
    unsafe { GetCursorPos(&raw mut pointer) }?;
    for &message in messages(button, target.version) {
        let (wparam, lparam) = parameters(target, message, pointer);
        // SAFETY: the parameters are numbers, not pointers; a stale window makes the call fail.
        unsafe { SendNotifyMessageW(target.owner.handle(), target.callback, wparam, lparam) }?;
    }
    Ok(())
}

const fn messages(button: TrayButton, version: u32) -> &'static [u32] {
    let is_recent = version >= 3;
    match button {
        TrayButton::Left if is_recent => &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
        TrayButton::Left => &[WM_LBUTTONDOWN, WM_LBUTTONUP],
        TrayButton::Double => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        TrayButton::Middle => &[WM_MBUTTONDOWN, WM_MBUTTONUP],
        TrayButton::Right if is_recent => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        TrayButton::Right => &[WM_RBUTTONDOWN, WM_RBUTTONUP],
    }
}

/// Version 4 puts the position first, and the icon next to the message.
fn parameters(target: Target, message: u32, pointer: POINT) -> (WPARAM, LPARAM) {
    if target.version < 4 {
        return (WPARAM(wide(target.id)), LPARAM(wide(message).cast_signed()));
    }
    // Only the low 16 bits of each fit: that is the documented limit.
    let place = pack(pointer.x.cast_unsigned(), pointer.y.cast_unsigned());
    let event = pack(message, target.id);
    (WPARAM(wide(place)), LPARAM(wide(event).cast_signed()))
}

const fn pack(low: u32, high: u32) -> u32 {
    (low & 0xFFFF) | (high << 16)
}

/// Lossless: Windows 11 runs on 64 bits only.
const fn wide(number: u32) -> usize {
    number as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows_list::WindowId;

    #[test]
    fn each_version_has_its_own_parameters() {
        let target = |version| Target {
            owner: WindowId::from_number(1),
            id: 7,
            callback: 1025,
            version,
        };
        let pointer = POINT { x: 0x0102, y: -2 };
        let old = parameters(target(3), WM_RBUTTONUP, pointer);
        assert_eq!(old, (WPARAM(7), LPARAM(0x0205)));
        let new = parameters(target(4), WM_RBUTTONUP, pointer);
        assert_eq!(new, (WPARAM(0xFFFE_0102), LPARAM(0x0007_0205)));
    }
}
