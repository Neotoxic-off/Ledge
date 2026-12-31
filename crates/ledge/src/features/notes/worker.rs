//! Reads and writes the notes. A note is saved soon after the last key, without being asked.

use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use jiff::{ZonedDateTime, civil::Time};
use ledge_core::{
    file_name::FileName,
    notes::{Hit, NoteError, NoteId, NoteInfo, NoteStore, OpenNote, Saved},
};

use crate::worker::{Reporter, Wake, wait};

const PAUSE: Duration = Duration::from_millis(400);
/// Someone who never pauses is saved this often.
const LONGEST_WAIT: Duration = Duration::from_secs(3);
const MAX_HITS: usize = 60;
/// The notebook of the first note.
const FIRST_NOTEBOOK: &str = "Notes";

pub enum NotesRequest {
    List,
    Open(NoteId),
    /// `None` for the first notebook.
    Create(Option<FileName>),
    CreateNotebook(String),
    /// The whole text of a note, ignored when another one was opened since.
    Edit(Opening, String),
    Rename(String),
    Delete(NoteId),
    Search(String),
    /// Writes the open note now.
    Flush,
}

/// Tells one opening of a note from the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Opening(u32);

pub struct Notebook {
    pub name: FileName,
    pub notes: Vec<NoteInfo>,
}

pub enum NotesUpdate {
    Library(Vec<Notebook>),
    Opened {
        opening: Opening,
        id: NoteId,
        text: String,
    },
    /// The open note has another title.
    Renamed(NoteId),
    Saved(Time),
    /// The file was changed elsewhere: it was left alone, and the open note is now this copy.
    Conflict(NoteId),
    Deleted(NoteId),
    Found {
        query: String,
        hits: Vec<Hit>,
    },
    Failed(String),
}

struct Desk<'worker> {
    store: NoteStore,
    open: Option<OpenNote>,
    /// Since when the open note differs from its file.
    unsaved_since: Option<Instant>,
    /// How long to wait before the next attempt to save.
    pause: Duration,
    opening: Opening,
    reporter: &'worker Reporter<NotesUpdate>,
}

pub fn run(store: NoteStore, requests: &Receiver<NotesRequest>, reporter: &Reporter<NotesUpdate>) {
    let mut desk = Desk {
        store,
        open: None,
        unsaved_since: None,
        pause: PAUSE,
        opening: Opening::default(),
        reporter,
    };
    loop {
        match wait(requests, desk.unsaved_since.map(|_| desk.pause)) {
            Wake::Request(request) => desk.serve(request),
            Wake::Timeout => desk.save(),
            Wake::Closed => return desk.save(),
        }
    }
}

impl Desk<'_> {
    fn serve(&mut self, request: NotesRequest) {
        if let NotesRequest::Edit(opening, text) = request {
            if opening == self.opening {
                self.edit(text);
            }
            return;
        }
        self.save();
        let replaces_note = matches!(request, NotesRequest::Open(_) | NotesRequest::Create(_));
        if replaces_note && self.unsaved_since.is_some() {
            // The text could not be written: opening another note would lose it.
            return;
        }
        let outcome = match request {
            NotesRequest::List => self.list(),
            NotesRequest::Open(id) => self.store.open(&id).map(|note| self.show(note)),
            NotesRequest::Create(notebook) => self.create(notebook),
            NotesRequest::CreateNotebook(title) => {
                self.store.create_notebook(&title).and_then(|_| self.list())
            }
            NotesRequest::Rename(title) => self.rename(&title),
            NotesRequest::Delete(id) => self.delete(id),
            NotesRequest::Search(query) => self.search(query),
            NotesRequest::Edit(..) | NotesRequest::Flush => Ok(()),
        };
        if let Err(error) = outcome {
            self.report(NotesUpdate::Failed(error.to_string()));
        }
    }

    fn edit(&mut self, text: String) {
        let Some(note) = &mut self.open else {
            return;
        };
        note.text = text;
        let since = *self.unsaved_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= LONGEST_WAIT {
            self.save();
        }
    }

    /// The text stays in memory when it cannot be written, and the next pause tries again.
    fn save(&mut self) {
        let Some(note) = &mut self.open else {
            return;
        };
        let update = match self.store.save(note) {
            Ok(saved) => {
                self.unsaved_since = None;
                self.pause = PAUSE;
                match saved {
                    Saved::Unchanged => return,
                    Saved::Written => NotesUpdate::Saved(ZonedDateTime::now().time()),
                    Saved::ConflictCopy(id) => NotesUpdate::Conflict(id),
                }
            }
            Err(error) => {
                self.pause = LONGEST_WAIT;
                NotesUpdate::Failed(error.to_string())
            }
        };
        self.report(update);
    }

    fn list(&self) -> Result<(), NoteError> {
        let library = self
            .store
            .notebooks()?
            .into_iter()
            .map(|name| {
                let notes = self.store.notes(&name)?;
                Ok(Notebook { name, notes })
            })
            .collect::<Result<_, NoteError>>()?;
        self.report(NotesUpdate::Library(library));
        Ok(())
    }

    fn show(&mut self, note: OpenNote) {
        self.opening = Opening(self.opening.0.wrapping_add(1));
        self.report(NotesUpdate::Opened {
            opening: self.opening,
            id: note.id().clone(),
            text: note.text.clone(),
        });
        self.open = Some(note);
        self.unsaved_since = None;
    }

    fn create(&mut self, notebook: Option<FileName>) -> Result<(), NoteError> {
        let notebook = notebook.unwrap_or_else(|| FileName::from_title(FIRST_NOTEBOOK));
        let note = self.store.create(&notebook, "New note")?;
        self.show(note);
        self.list()
    }

    fn rename(&mut self, title: &str) -> Result<(), NoteError> {
        let Some(note) = &mut self.open else {
            return Ok(());
        };
        let outcome = self.store.rename(note, title);
        // A refused title goes back to the old one on the screen.
        let id = note.id().clone();
        self.report(NotesUpdate::Renamed(id));
        outcome?;
        self.list()
    }

    fn delete(&mut self, id: NoteId) -> Result<(), NoteError> {
        self.store.delete(&id)?;
        if self.open.as_ref().is_some_and(|note| *note.id() == id) {
            self.open = None;
            self.unsaved_since = None;
        }
        self.report(NotesUpdate::Deleted(id));
        self.list()
    }

    fn search(&self, query: String) -> Result<(), NoteError> {
        let hits = self.store.search(&query, MAX_HITS)?.hits;
        self.report(NotesUpdate::Found { query, hits });
        Ok(())
    }

    fn report(&self, update: NotesUpdate) {
        // When nobody listens the requests are closed too: the thread ends by itself.
        let _is_heard = self.reporter.report(update);
    }
}
