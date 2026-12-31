//! The keys that panels react to.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1,
    VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Tab,
    Space,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F1,
    /// A letter in upper case or a digit.
    Character(char),
}

/// A key with the modifiers held at that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub has_control: bool,
    pub has_shift: bool,
    pub has_alt: bool,
}

impl KeyPress {
    /// Reads the modifiers of the message being handled. `None` for a key Ledge never uses.
    pub(super) fn from_code(code: u16) -> Option<Self> {
        Some(Self {
            key: Key::from_code(code)?,
            has_control: is_down(VK_CONTROL),
            has_shift: is_down(VK_SHIFT),
            has_alt: is_down(VK_MENU),
        })
    }

    /// The letter or digit pressed with Control and nothing else.
    #[must_use]
    pub fn control_character(self) -> Option<char> {
        match self.key {
            Key::Character(character) if self.has_control && !self.has_alt && !self.has_shift => {
                Some(character)
            }
            _ => None,
        }
    }
}

impl Key {
    fn from_code(code: u16) -> Option<Self> {
        let key = match VIRTUAL_KEY(code) {
            VK_ESCAPE => Self::Escape,
            VK_RETURN => Self::Enter,
            VK_TAB => Self::Tab,
            VK_SPACE => Self::Space,
            VK_BACK => Self::Backspace,
            VK_DELETE => Self::Delete,
            VK_LEFT => Self::Left,
            VK_RIGHT => Self::Right,
            VK_UP => Self::Up,
            VK_DOWN => Self::Down,
            VK_HOME => Self::Home,
            VK_END => Self::End,
            VK_PRIOR => Self::PageUp,
            VK_NEXT => Self::PageDown,
            VK_F1 => Self::F1,
            _ => return character(code).map(Self::Character),
        };
        Some(key)
    }
}

/// Windows gives letters and digits the code of their character.
fn character(code: u16) -> Option<char> {
    let character = char::from(u8::try_from(code).ok()?);
    (character.is_ascii_uppercase() || character.is_ascii_digit()).then_some(character)
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: only reads the keyboard state of this thread.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits_keep_their_character() {
        assert_eq!(Key::from_code(0x4E), Some(Key::Character('N')));
        assert_eq!(Key::from_code(0x37), Some(Key::Character('7')));
        assert_eq!(Key::from_code(0x1B), Some(Key::Escape));
        // The left Windows key.
        assert_eq!(Key::from_code(0x5B), None);
    }
}
