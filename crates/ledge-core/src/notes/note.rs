//! One note: where it is, and its text while it is edited.

use std::fs::DirEntry;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::EXTENSION;
use crate::file_name::FileName;

/// Where a note is. Always inside the notes folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NoteId {
    pub notebook: FileName,
    pub name: FileName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteInfo {
    pub id: NoteId,
    pub modified: SystemTime,
}

impl NoteInfo {
    /// `None` for a file that is not a note.
    pub(super) fn from_entry(entry: &DirEntry, notebook: &FileName) -> Option<Self> {
        let path = entry.path();
        let details = entry.metadata().ok()?;
        let is_note = details.is_file() && path.extension()?.eq_ignore_ascii_case(EXTENSION);
        let name = FileName::try_from(path.file_stem()?.to_str()?.to_owned()).ok()?;
        let id = NoteId {
            notebook: notebook.clone(),
            name,
        };
        let modified = details.modified().ok()?;
        is_note.then_some(Self { id, modified })
    }
}

/// A note being edited: change `text`, then call [`super::NoteStore::save`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenNote {
    pub(super) id: NoteId,
    pub text: String,
    /// What the file held when Ledge last read or wrote it.
    last_seen: String,
}

impl OpenNote {
    pub(super) fn unmodified(id: NoteId, text: String) -> Self {
        Self {
            id,
            last_seen: text.clone(),
            text,
        }
    }

    #[must_use]
    pub const fn id(&self) -> &NoteId {
        &self.id
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.text != self.last_seen
    }

    /// True when the file was changed elsewhere, and not into the same text.
    pub(super) fn conflicts_with(&self, on_disk: &str) -> bool {
        on_disk != self.last_seen && on_disk != self.text
    }

    pub(super) fn mark_saved(&mut self) {
        self.last_seen.clone_from(&self.text);
    }
}

/// What a save did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Unchanged,
    Written,
    /// The file was changed elsewhere. It was left alone, and the open note is now this copy.
    ConflictCopy(NoteId),
}
