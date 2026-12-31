//! Notes: notebooks of plain text files, saved while they are typed.

mod list;
mod view;
mod worker;

use std::{
    cell::{Cell, Ref, RefCell},
    path::Path,
};

use jiff::civil::Time;
use ledge_core::notes::{Hit, NoteId, NoteStore};
use ledge_win::shell::Waker;

use crate::hour::hour;
use crate::worker::Worker;
pub use view::NotesView;
use worker::{Notebook, NotesRequest, NotesUpdate, Opening, run};

const NOTES_FOLDER: &str = "Notes";
const LINE_FEED: &str = "\n";
const WINDOWS_LINE_FEED: &str = "\r\n";

/// The note in the editor, as the worker last gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenedNote {
    opening: Opening,
    id: NoteId,
    text: String,
    line_feed: &'static str,
}

/// How far the open note is from its file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Status {
    #[default]
    Untouched,
    Saving,
    Saved(Time),
    /// The file changed elsewhere, so the text went to a copy with this name.
    Conflict(String),
    Failed(String),
}

#[derive(Default)]
struct State {
    library: Vec<Notebook>,
    opened: Option<OpenedNote>,
    status: Status,
    query: String,
    hits: Vec<Hit>,
}

pub struct Notes {
    state: RefCell<State>,
    worker: Worker<NotesRequest, NotesUpdate>,
    /// Changes when something else has to be shown.
    revision: Cell<u32>,
    /// Changes when the editor must take another text.
    opening: Cell<u32>,
}

impl Notes {
    pub fn start(folder: &Path, waker: Waker) -> Self {
        let store = NoteStore::new(folder.join(NOTES_FOLDER));
        Self {
            state: RefCell::default(),
            worker: Worker::start("notes", waker, move |requests, reporter| {
                run(store, requests, reporter);
            })
            .writing(),
            revision: Cell::new(0),
            opening: Cell::new(0),
        }
    }

    /// Takes what the worker reported.
    pub fn poll(&self) {
        for update in self.worker.updates() {
            if matches!(update, NotesUpdate::Opened { .. } | NotesUpdate::Deleted(_)) {
                self.opening.set(self.opening.get().wrapping_add(1));
            }
            self.state.borrow_mut().take(update);
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    fn state(&self) -> Ref<'_, State> {
        self.state.borrow()
    }

    fn edit(&self, text: &str) {
        let mut state = self.state.borrow_mut();
        let Some(opened) = &state.opened else {
            return;
        };
        let written = text.replace(LINE_FEED, opened.line_feed);
        let opening = opened.opening;
        state.status = Status::Saving;
        drop(state);
        self.ask(NotesRequest::Edit(opening, written));
    }

    fn ask(&self, request: NotesRequest) {
        if !self.worker.send(request) {
            eprintln!("ledge: the thread of the notes has stopped");
        }
    }
}

impl OpenedNote {
    /// The editor works with single line feeds; the file keeps its own kind.
    fn new(opening: Opening, id: NoteId, text: &str) -> Self {
        let line_feed = if text.contains(WINDOWS_LINE_FEED) {
            WINDOWS_LINE_FEED
        } else {
            LINE_FEED
        };
        Self {
            opening,
            id,
            text: text.replace(WINDOWS_LINE_FEED, LINE_FEED),
            line_feed,
        }
    }
}

impl State {
    fn take(&mut self, update: NotesUpdate) {
        match update {
            NotesUpdate::Library(library) => self.library = library,
            NotesUpdate::Opened { opening, id, text } => {
                self.opened = Some(OpenedNote::new(opening, id, &text));
                self.status = Status::Untouched;
            }
            NotesUpdate::Renamed(id) => self.rename(id),
            NotesUpdate::Saved(time) => self.status = Status::Saved(time),
            NotesUpdate::Conflict(id) => {
                self.status = Status::Conflict(id.name.to_string());
                self.rename(id);
            }
            NotesUpdate::Deleted(id) => {
                if self.opened.as_ref().is_some_and(|opened| opened.id == id) {
                    self.opened = None;
                }
            }
            NotesUpdate::Found { query, hits } => {
                self.query = query;
                self.hits = hits;
            }
            NotesUpdate::Failed(message) => self.status = Status::Failed(message),
        }
    }

    fn rename(&mut self, id: NoteId) {
        if let Some(opened) = &mut self.opened {
            opened.id = id;
        }
    }

    fn status_line(&self) -> String {
        match &self.status {
            Status::Untouched => String::new(),
            Status::Saving => "Saving".to_owned(),
            Status::Saved(time) => format!("Saved {}", hour(*time)),
            Status::Conflict(name) => {
                format!("This note was changed elsewhere. Your text is in “{name}”.")
            }
            Status::Failed(message) => message.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use ledge_core::file_name::FileName;

    use super::*;

    fn id(name: &str) -> NoteId {
        NoteId {
            notebook: FileName::from_title("Home"),
            name: FileName::from_title(name),
        }
    }

    #[test]
    fn a_conflict_moves_the_editor_to_the_copy() {
        let mut state = State::default();
        state.take(NotesUpdate::Opened {
            opening: Opening::default(),
            id: id("list"),
            text: "a\r\nb".to_owned(),
        });
        let opened = state.opened.clone();
        assert_eq!(
            opened.map(|note| (note.text, note.line_feed)),
            Some(("a\nb".to_owned(), "\r\n"))
        );
        state.take(NotesUpdate::Conflict(id("copy")));
        assert_eq!(
            state.opened.as_ref().map(|note| note.id.clone()),
            Some(id("copy"))
        );
        assert!(state.status_line().contains("copy"));
        state.take(NotesUpdate::Deleted(id("list")));
        assert!(state.opened.is_some());
        state.take(NotesUpdate::Deleted(id("copy")));
        assert_eq!(state.opened, None);
    }
}
