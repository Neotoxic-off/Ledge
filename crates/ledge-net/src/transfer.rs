//! The common shape of a download, whatever program runs it.

use serde::{Deserialize, Serialize};

use crate::{Bytes, BytesPerSecond, PlainText};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    pub id: TransferId,
    pub name: PlainText,
    pub received: Bytes,
    /// `None` while the size is unknown.
    pub total: Option<Bytes>,
    pub speed: BytesPerSecond,
    pub state: TransferState,
}

/// Unique within its source only: two browsers can both have a download 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TransferId(PlainText);

impl TransferId {
    pub(crate) fn new(id: &str) -> Self {
        Self(PlainText::line(id))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// What the user can ask of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    Pause,
    Resume,
    /// Cannot be undone.
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferState {
    Downloading,
    Queued,
    Paused,
    Completed,
    Failed,
}
