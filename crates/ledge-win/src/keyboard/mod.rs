//! Shortcuts that work in every program.

mod hook;
mod hotkey;
mod interceptor;

use std::ops::BitOr;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
    VK_MENU, VK_SHIFT, VK_TAB,
};

pub use hook::KeyboardHook;
pub(crate) use hook::{OWN_INPUT, UNASSIGNED_KEY, use_windows_key};
pub use hotkey::HotKey;
pub use interceptor::{AltTab, Direction, Interception, KeyboardEvent, StartKey};

/// Set by `GetAsyncKeyState` while the key is down.
const DOWN_BIT: i16 = i16::MIN;

/// A set of modifier keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Modifiers(u32);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const ALT: Self = Self(MOD_ALT.0);
    pub const CONTROL: Self = Self(MOD_CONTROL.0);
    pub const SHIFT: Self = Self(MOD_SHIFT.0);
    pub const WINDOWS: Self = Self(MOD_WIN.0);

    fn flags(self) -> HOT_KEY_MODIFIERS {
        HOT_KEY_MODIFIERS(self.0)
    }
}

impl BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// A key, by its Windows virtual key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(u32);

impl Key {
    pub const TAB: Self = Self(VK_TAB.0 as u32);

    /// The key of a letter from A to Z or of a digit. `None` for another character.
    #[must_use]
    pub fn from_character(character: char) -> Option<Self> {
        // Windows gives these keys the code of their character.
        character
            .is_ascii_alphanumeric()
            .then(|| Self(u32::from(character.to_ascii_uppercase())))
    }

    /// The key that Windows gives this virtual-key code.
    #[must_use]
    pub fn from_virtual_key(code: u8) -> Self {
        Self(u32::from(code))
    }
}

/// Keys pressed together. No other modifier may be held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Combination {
    pub modifiers: Modifiers,
    pub key: Key,
}

/// Whether Alt is held at this instant, whatever window has the keyboard.
#[must_use]
pub fn is_alt_held() -> bool {
    is_down(VK_MENU)
}

/// Whether the user holds Shift.
#[must_use]
pub fn is_shift_down() -> bool {
    is_down(VK_SHIFT)
}

pub(crate) fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: takes no pointer and only reads.
    let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
    state & DOWN_BIT != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits_have_a_key_and_other_characters_do_not() {
        assert_eq!(Key::from_character('g'), Some(Key(0x47)));
        assert_eq!(Key::from_character('G'), Some(Key(0x47)));
        assert_eq!(Key::from_character('0'), Some(Key(0x30)));
        assert_eq!(Key::from_character('é'), None);
        assert_eq!(Key::from_character(' '), None);
    }
}
