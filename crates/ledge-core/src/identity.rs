//! Names of the things Windows knows: apps, monitors and windows.

use serde::{Deserialize, Serialize};

/// Path of a program, or its application user model ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppId(pub String);

impl AppId {
    /// Compares like Windows does: the case does not matter.
    #[must_use]
    pub fn is_same_app(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

/// Stable device name of a monitor.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MonitorId(pub String);

/// An icon that a program puts next to the clock, under a name that lasts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrayIconId(pub String);

/// Handle of an open window, valid until it closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(pub isize);
