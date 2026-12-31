//! Notes: one folder per notebook, one plain text file per note.

mod folder;
mod lines;
mod note;
mod search;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::PathBuf;

use thiserror::Error;

pub use lines::{Check, HeadingLevel, Line, LineNumber, parse_lines, toggle_checkbox};
pub use note::{NoteId, NoteInfo, OpenNote, Saved};
pub use search::{Hit, HitPlace, SearchResults};

use crate::file_name::FileName;
use crate::store::{StoreError, read_text, write_atomic};
use crate::text::fold;
use folder::{first_free, folder_entries};

const EXTENSION: &str = "txt";
/// Deleted notes go here; the leading dot keeps it out of the notebooks.
const TRASH: &str = ".trash";
const CONFLICT: &str = "(conflict)";

#[derive(Debug, Error)]
pub enum NoteError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("“{0}” no longer exists")]
    Missing(FileName),
    #[error("“{0}” already exists")]
    Exists(FileName),
}

/// The folder that holds the notebooks.
#[derive(Debug, Clone)]
pub struct NoteStore {
    root: PathBuf,
}

impl NoteStore {
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn path(&self, id: &NoteId) -> PathBuf {
        self.root
            .join(id.notebook.as_str())
            .join(format!("{}.{EXTENSION}", id.name))
    }

    /// The notebooks, in alphabetical order.
    ///
    /// # Errors
    /// `NoteError::Store` when the notes folder cannot be read.
    pub fn notebooks(&self) -> Result<Vec<FileName>, NoteError> {
        let mut names: Vec<FileName> = folder_entries(&self.root)?
            .into_iter()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|name| FileName::try_from(name).ok())
            .collect();
        names.sort_by_cached_key(|name| fold(name.as_str()));
        Ok(names)
    }

    /// Creates an empty notebook.
    ///
    /// # Errors
    /// `NoteError::Exists`, or `NoteError::Store` when the folder cannot be created.
    pub fn create_notebook(&self, title: &str) -> Result<FileName, NoteError> {
        let name = FileName::from_title(title);
        let path = self.root.join(name.as_str());
        if path.exists() {
            return Err(NoteError::Exists(name));
        }
        fs::create_dir_all(&path).map_err(|source| StoreError::write(&path, source))?;
        Ok(name)
    }

    /// The notes of a notebook, last modified first. A missing notebook is empty.
    ///
    /// # Errors
    /// `NoteError::Store` when the notebook cannot be read.
    pub fn notes(&self, notebook: &FileName) -> Result<Vec<NoteInfo>, NoteError> {
        let mut notes: Vec<NoteInfo> = folder_entries(&self.root.join(notebook.as_str()))?
            .iter()
            .filter_map(|entry| NoteInfo::from_entry(entry, notebook))
            .collect();
        notes.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        Ok(notes)
    }

    /// Creates an empty note, adding a number to the title when it is taken.
    ///
    /// # Errors
    /// `NoteError::Store` when the file cannot be written.
    pub fn create(&self, notebook: &FileName, title: &str) -> Result<OpenNote, NoteError> {
        let id = self.free_id(notebook, FileName::from_title(title));
        write_atomic(&self.path(&id), b"")?;
        Ok(OpenNote::unmodified(id, String::new()))
    }

    /// # Errors
    /// `NoteError::Missing`, or `NoteError::Store` when the file is not readable text.
    pub fn open(&self, id: &NoteId) -> Result<OpenNote, NoteError> {
        let text = read_text(&self.path(id))?.ok_or_else(|| NoteError::Missing(id.name.clone()))?;
        Ok(OpenNote::unmodified(id.clone(), text))
    }

    /// Writes the note if it changed. A file changed elsewhere since it was read is never overwritten.
    ///
    /// # Errors
    /// `NoteError::Store` when a file cannot be read or written; the text stays in `note`.
    pub fn save(&self, note: &mut OpenNote) -> Result<Saved, NoteError> {
        if !note.is_modified() {
            return Ok(Saved::Unchanged);
        }
        let path = self.path(&note.id);
        // shortcut: a change made between this read and the rename is lost, use a file lock if that ever happens
        let on_disk = read_text(&path)?;
        // A file deleted elsewhere is written again: nothing is lost that way.
        let saved = if on_disk.is_some_and(|text| note.conflicts_with(&text)) {
            let id = self.free_id(&note.id.notebook, note.id.name.with_suffix(CONFLICT));
            write_atomic(&self.path(&id), note.text.as_bytes())?;
            note.id = id.clone();
            Saved::ConflictCopy(id)
        } else {
            write_atomic(&path, note.text.as_bytes())?;
            Saved::Written
        };
        note.mark_saved();
        Ok(saved)
    }

    /// Gives a note another title. Unsaved text stays in `note`.
    ///
    /// # Errors
    /// `NoteError::Exists` when another note has this title, `NoteError::Store` when the file cannot be renamed.
    pub fn rename(&self, note: &mut OpenNote, title: &str) -> Result<(), NoteError> {
        let id = NoteId {
            notebook: note.id.notebook.clone(),
            name: FileName::from_title(title),
        };
        let (from, to) = (self.path(&note.id), self.path(&id));
        // Windows sees `note` and `Note` as the same file, and changing the case is allowed.
        let is_same_file = id.name.as_str().to_lowercase() == note.id.name.as_str().to_lowercase();
        if to.exists() && !is_same_file {
            return Err(NoteError::Exists(id.name));
        }
        fs::rename(&from, &to).map_err(|source| StoreError::write(&from, source))?;
        note.id = id;
        Ok(())
    }

    /// Moves a note to the `.trash` folder of the notes and returns where it is.
    ///
    /// # Errors
    /// `NoteError::Missing`, or `NoteError::Store` when the file cannot be moved.
    pub fn delete(&self, id: &NoteId) -> Result<PathBuf, NoteError> {
        let from = self.path(id);
        if !from.exists() {
            return Err(NoteError::Missing(id.name.clone()));
        }
        let trash = self.root.join(TRASH);
        fs::create_dir_all(&trash).map_err(|source| StoreError::write(&trash, source))?;
        let in_trash = |name: &FileName| trash.join(format!("{name}.{EXTENSION}"));
        let name = id.notebook.with_suffix(format_args!("- {}", id.name));
        let to = in_trash(&first_free(name, |name| in_trash(name).exists()));
        fs::rename(&from, &to).map_err(|source| StoreError::write(&from, source))?;
        Ok(to)
    }

    fn free_id(&self, notebook: &FileName, wanted: FileName) -> NoteId {
        let id = |name: FileName| NoteId {
            notebook: notebook.clone(),
            name,
        };
        id(first_free(wanted, |name| {
            self.path(&id(name.clone())).exists()
        }))
    }
}
