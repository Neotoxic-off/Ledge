//! Keys and modifiers, with the codes Windows gives them.

use std::fmt;

/// Modifier keys, with the bits of the Win32 `MOD_*` constants.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const ALT: Self = Self(1);
    pub const CTRL: Self = Self(2);
    pub const SHIFT: Self = Self(4);
    pub const WIN: Self = Self(8);

    /// In the order they are shown.
    pub(super) const NAMES: [(Self, &'static str); 4] = [
        (Self::WIN, "Win"),
        (Self::CTRL, "Ctrl"),
        (Self::ALT, "Alt"),
        (Self::SHIFT, "Shift"),
    ];

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// `None` when the word is not a modifier.
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "win" | "windows" => Some(Self::WIN),
            "ctrl" | "control" => Some(Self::CTRL),
            "alt" => Some(Self::ALT),
            "shift" => Some(Self::SHIFT),
            _ => None,
        }
    }
}

/// A key, identified by its Win32 virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(u8);

const NAMED_KEYS: [(&str, u8); 16] = [
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Escape", 0x1B),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("PrintScreen", 0x2C),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
];
const F1: u8 = 0x70;
const FUNCTION_KEYS: u8 = 24;

impl Key {
    pub const ENTER: Self = Self(0x0D);
    pub(super) const PAGE_UP: Self = Self(0x21);
    pub(super) const PAGE_DOWN: Self = Self(0x22);
    pub(super) const END: Self = Self(0x23);
    pub(super) const HOME: Self = Self(0x24);
    pub const LEFT: Self = Self(0x25);
    pub const UP: Self = Self(0x26);
    pub const RIGHT: Self = Self(0x27);
    pub const DOWN: Self = Self(0x28);

    /// The key of a digit or a capital letter, whose code is its ASCII value.
    pub(super) const fn ascii(character: u8) -> Self {
        Self(character)
    }

    /// The key for a virtual-key code, when a shortcut can use it.
    #[must_use]
    pub fn from_virtual_key(code: u8) -> Option<Self> {
        let key = Self(code);
        let is_known = code.is_ascii_digit()
            || code.is_ascii_uppercase()
            || key.is_function_key()
            || NAMED_KEYS.iter().any(|(_, named)| *named == code);
        is_known.then_some(key)
    }

    #[must_use]
    pub const fn virtual_key(self) -> u8 {
        self.0
    }

    pub(super) fn parse(name: &str) -> Option<Self> {
        if let [character] = name.as_bytes()
            && character.is_ascii_alphanumeric()
        {
            return Some(Self::ascii(character.to_ascii_uppercase()));
        }
        let named = NAMED_KEYS
            .iter()
            .find(|(named, _)| named.eq_ignore_ascii_case(name));
        if let Some((_, code)) = named {
            return Some(Self(*code));
        }
        let number: u8 = name.strip_prefix(['F', 'f'])?.parse().ok()?;
        let is_function_key = (1..=FUNCTION_KEYS).contains(&number);
        is_function_key.then(|| Self(F1 + number - 1))
    }

    pub(super) const fn is_function_key(self) -> bool {
        self.0 >= F1 && self.0 < F1 + FUNCTION_KEYS
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_function_key() {
            return write!(f, "F{}", self.0 - F1 + 1);
        }
        match NAMED_KEYS.iter().find(|(_, code)| *code == self.0) {
            Some((name, _)) => f.write_str(name),
            None => write!(f, "{}", char::from(self.0)),
        }
    }
}
