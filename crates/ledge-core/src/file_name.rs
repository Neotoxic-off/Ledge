//! File names that Windows accepts and that stay in their folder.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::text::{CharLimit, sanitize};

const MAX_LENGTH: CharLimit = CharLimit(80);
const UNTITLED: &str = "Untitled";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("this is not a valid file name")]
pub struct InvalidFileName;

/// A name without folder, device name or forbidden character.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FileName(String);

impl FileName {
    /// Turns any title into a file name, changing as little as possible.
    #[must_use]
    pub fn from_title(title: &str) -> Self {
        let allowed: String = sanitize(title, MAX_LENGTH)
            .chars()
            .map(|c| if is_forbidden(c) { '-' } else { c })
            .collect();
        let name = allowed
            .trim_start_matches(['.', ' '])
            .trim_end_matches(['.', ' ']);
        if name.is_empty() {
            Self(UNTITLED.to_owned())
        } else if is_device(name) {
            Self(format!("_{name}"))
        } else {
            Self(name.to_owned())
        }
    }

    /// Adds ` 2`, ` (conflict)` or ` - other name` at the end. `suffix` has to be valid in a file name.
    pub(crate) fn with_suffix(&self, suffix: impl fmt::Display) -> Self {
        Self(format!("{} {suffix}", self.0))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for FileName {
    type Error = InvalidFileName;

    fn try_from(name: String) -> Result<Self, InvalidFileName> {
        let is_valid = !name.is_empty()
            && !name.contains(is_forbidden)
            && !name.starts_with('.')
            && !name.ends_with(['.', ' '])
            && !is_device(&name);
        is_valid.then_some(Self(name)).ok_or(InvalidFileName)
    }
}

impl From<FileName> for String {
    fn from(name: FileName) -> Self {
        name.0
    }
}

impl fmt::Display for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const fn is_forbidden(c: char) -> bool {
    c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// `NUL` and the like open a device, whatever the extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_uppercase();
    let is_port = |prefix: &str| {
        let number = upper.strip_prefix(prefix);
        number.is_some_and(|number| {
            let is_digit = |c: char| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³');
            number.chars().count() == 1 && number.chars().all(is_digit)
        })
    };
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || is_port("COM")
        || is_port("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn from_title_gives_names_accepted_by_windows() {
        let cases = [
            ("Shopping list", "Shopping list"),
            ("a/b\\c:d*e?f\"g<h>i|j", "a-b-c-d-e-f-g-h-i-j"),
            ("..\\..\\evil", "-..-evil"),
            ("..", "Untitled"),
            ("  ", "Untitled"),
            ("name. . ", "name"),
            ("con", "_con"),
            ("NUL.txt", "_NUL.txt"),
            ("com1", "_com1"),
            ("LPT²", "_LPT²"),
            ("console", "console"),
            ("com10", "com10"),
        ];
        for (title, expected) in cases {
            assert_eq!(FileName::from_title(title).as_str(), expected, "{title}");
        }
    }

    #[test]
    fn names_are_checked_when_loaded() {
        for name in ["", "..", ".hidden", "a\\b", "a:b", "nul", "a.", "a "] {
            let result = FileName::try_from(name.to_owned());
            assert_eq!(result, Err(InvalidFileName), "{name:?}");
        }
    }

    proptest! {
        #[test]
        fn any_title_gives_a_valid_name(title in any::<String>()) {
            let name = FileName::from_title(&title);
            prop_assert_eq!(FileName::try_from(name.as_str().to_owned()), Ok(name));
        }
    }
}
