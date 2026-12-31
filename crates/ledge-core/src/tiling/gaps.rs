//! The space that the layouts leave empty.

use serde::{Deserialize, Serialize};

/// A space, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gap(pub i32);

impl Gap {
    pub const MAX: Self = Self(48);
}

impl Default for Gap {
    fn default() -> Self {
        Self(8)
    }
}

/// The space between the windows, and the one around all of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Gaps {
    pub inner: Gap,
    pub outer: Gap,
}

impl Gaps {
    pub const NONE: Self = Self::even(Gap(0));

    /// The same space everywhere.
    #[must_use]
    pub const fn even(gap: Gap) -> Self {
        Self {
            inner: gap,
            outer: gap,
        }
    }
}
