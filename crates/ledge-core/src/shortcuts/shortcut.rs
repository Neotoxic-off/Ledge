//! A key with its modifiers, written `Win+Alt+M`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::key::{Key, Modifiers};

/// Why a text is not a shortcut. The message can be shown as it is.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShortcutError {
    #[error("“{0}” is not a key")]
    UnknownKey(String),
    #[error("Add a key to the shortcut")]
    NoKey,
    #[error("A shortcut has only one key besides Win, Ctrl, Alt and Shift")]
    SeveralKeys,
    #[error("Add Win, Ctrl or Alt to the shortcut")]
    NoModifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Shortcut {
    pub(super) modifiers: Modifiers,
    pub(super) key: Key,
}

impl Shortcut {
    /// # Errors
    /// `ShortcutError::NoModifier` when the shortcut would capture a key used for typing.
    pub fn new(modifiers: Modifiers, key: Key) -> Result<Self, ShortcutError> {
        let types_text = matches!(modifiers, Modifiers::NONE | Modifiers::SHIFT);
        if types_text && !key.is_function_key() {
            return Err(ShortcutError::NoModifier);
        }
        Ok(Self { modifiers, key })
    }

    #[must_use]
    pub const fn modifiers(self) -> Modifiers {
        self.modifiers
    }

    #[must_use]
    pub const fn key(self) -> Key {
        self.key
    }
}

impl FromStr for Shortcut {
    type Err = ShortcutError;

    fn from_str(text: &str) -> Result<Self, ShortcutError> {
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        for name in text.split('+').map(str::trim) {
            if name.is_empty() {
                return Err(ShortcutError::NoKey);
            }
            if let Some(modifier) = Modifiers::parse(name) {
                modifiers = modifiers.with(modifier);
                continue;
            }
            if key.is_some() {
                return Err(ShortcutError::SeveralKeys);
            }
            let parsed = Key::parse(name);
            key = Some(parsed.ok_or_else(|| ShortcutError::UnknownKey(name.to_owned()))?);
        }
        Self::new(modifiers, key.ok_or(ShortcutError::NoKey)?)
    }
}

impl TryFrom<String> for Shortcut {
    type Error = ShortcutError;

    fn try_from(text: String) -> Result<Self, ShortcutError> {
        text.parse()
    }
}

impl From<Shortcut> for String {
    fn from(shortcut: Shortcut) -> Self {
        shortcut.to_string()
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (modifier, name) in Modifiers::NAMES {
            if self.modifiers.contains(modifier) {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", self.key)
    }
}
