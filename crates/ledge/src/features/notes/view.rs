//! The notes panel: the list on the left, the editor on the right.

mod draw;

use std::rc::Rc;

use ledge_core::file_name::FileName;
use ledge_core::notes::{LineNumber, toggle_checkbox};
use ledge_win::Result;
use ledge_win::canvas::Rect;
use ledge_win::surface::{Key, KeyPress};

use super::list::{Entry, ListRow, hits, notebooks, notes};
use super::worker::NotesRequest;
use super::{Notes, State};
use crate::panel::{KeyHint, PanelSize, Response, View};
use crate::ui::{Gesture, Point, Scroll, TextField, Ui};

const SIZE: PanelSize = PanelSize {
    width: 840.0,
    height: 560.0,
};
const PADDING: f32 = 16.0;
const LIST: f32 = 264.0;
const GAP: f32 = 8.0;
const COLUMN_GAP: f32 = 16.0;
const FOOT: f32 = 44.0;

const KEYS: &[KeyHint] = &[
    KeyHint::new("Ctrl+N", "New note"),
    KeyHint::new("Ctrl+Z", "Undo"),
    KeyHint::new("# Title", "Heading, also ## and ###"),
    KeyHint::new("- [ ] text", "Something to tick"),
    KeyHint::new("Enter", "In the title: rename"),
];

/// What the list shows while nothing is searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shelf {
    Notes,
    Notebooks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotesAction {
    Search,
    ToggleShelf,
    Row(usize),
    Title,
    Text,
    ToggleCheck(LineNumber),
    New,
    Delete,
    /// Makes a notebook named after the search field.
    NewNotebook,
}

pub struct NotesView {
    notes: Rc<Notes>,
    query: TextField,
    title: TextField,
    /// The name of the open note, as the title field last took it.
    known_title: String,
    text: TextField,
    shelf: Shelf,
    /// `None` for every notebook.
    notebook: Option<FileName>,
    list: Scroll,
    page: Scroll,
    revision: u32,
    opening: u32,
    must_focus_title: bool,
}

impl NotesView {
    pub fn new(notes: Rc<Notes>) -> Self {
        notes.ask(NotesRequest::List);
        let mut view = Self {
            query: TextField::default(),
            title: TextField::default(),
            known_title: String::new(),
            text: TextField::paragraphs(""),
            shelf: Shelf::Notes,
            notebook: None,
            list: Scroll::default(),
            page: Scroll::default(),
            revision: notes.revision.get(),
            opening: notes.opening.get(),
            must_focus_title: false,
            notes,
        };
        view.take_note();
        view
    }

    /// Puts the open note in the editor.
    fn take_note(&mut self) {
        let state = self.notes.state();
        let text = state.opened.as_ref().map_or("", |note| &note.text);
        self.text = TextField::paragraphs(text);
        drop(state);
        self.page = Scroll::default();
        self.take_title();
    }

    /// Follows the name of the open note, which a rename or a conflict changes.
    fn take_title(&mut self) {
        let state = self.notes.state();
        let title = state.opened.as_ref().map(|note| note.id.name.to_string());
        drop(state);
        self.known_title = title.unwrap_or_default();
        self.title = TextField::new(&self.known_title);
    }

    fn has_new_title(&self) -> bool {
        let state = self.notes.state();
        let opened = state.opened.as_ref();
        opened.is_some_and(|note| note.id.name.as_str() != self.known_title)
    }

    fn is_searching(&self) -> bool {
        !self.query.text().trim().is_empty()
    }

    fn rows(&self, state: &State) -> Vec<ListRow> {
        match self.shelf {
            Shelf::Notebooks => notebooks(state),
            Shelf::Notes if self.is_searching() => hits(state),
            Shelf::Notes => notes(state, self.notebook.as_ref()),
        }
    }

    /// Renames the open note when its title was edited.
    fn keep_title(&self) {
        let title = self.title.text();
        let is_open = self.notes.state().opened.is_some();
        if is_open && title != self.known_title && !title.trim().is_empty() {
            self.notes.ask(NotesRequest::Rename(title.to_owned()));
        }
    }

    fn search(&mut self, gesture: Gesture) -> Response {
        let before = self.query.text().to_owned();
        if !self.query.apply(gesture) {
            return Response::Ignored;
        }
        if self.query.text() != before && self.shelf == Shelf::Notes {
            let query = self.query.text().to_owned();
            self.notes.ask(NotesRequest::Search(query));
        }
        Response::Redraw
    }

    fn write(&mut self, gesture: Gesture) -> Response {
        let before = self.text.text().to_owned();
        if !self.text.apply(gesture) {
            return Response::Ignored;
        }
        if self.text.text() != before {
            self.notes.edit(self.text.text());
        }
        Response::Redraw
    }

    fn toggle_check(&mut self, line: LineNumber) -> Response {
        let Some(text) = toggle_checkbox(self.text.text(), line) else {
            return Response::Ignored;
        };
        self.text.replace_text(text);
        self.notes.edit(self.text.text());
        Response::Redraw
    }

    fn open_row(&mut self, index: usize) -> Response {
        let row = self.rows(&self.notes.state()).into_iter().nth(index);
        match row.map(|row| row.entry) {
            Some(Entry::Note(id)) => {
                self.keep_title();
                self.notes.ask(NotesRequest::Open(id));
            }
            Some(Entry::Notebook(notebook)) => {
                self.notebook = notebook;
                self.show_shelf(Shelf::Notes);
            }
            None => return Response::Ignored,
        }
        Response::Redraw
    }

    fn show_shelf(&mut self, wanted: Shelf) {
        self.shelf = wanted;
        self.query.clear();
        self.list = Scroll::default();
    }

    fn create(&mut self) -> Response {
        self.keep_title();
        self.must_focus_title = true;
        let first = self
            .notes
            .state()
            .library
            .first()
            .map(|book| book.name.clone());
        let notebook = self.notebook.clone().or(first);
        self.notes.ask(NotesRequest::Create(notebook));
        Response::Redraw
    }

    fn create_notebook(&mut self) -> Response {
        if !self.is_searching() {
            return Response::Ignored;
        }
        let title = self.query.text().to_owned();
        self.notes.ask(NotesRequest::CreateNotebook(title));
        self.query.clear();
        Response::Redraw
    }

    fn delete(&self) -> Response {
        let id = self
            .notes
            .state()
            .opened
            .as_ref()
            .map(|note| note.id.clone());
        let Some(id) = id else {
            return Response::Ignored;
        };
        self.notes.ask(NotesRequest::Delete(id));
        Response::Redraw
    }
}

impl View for NotesView {
    type Action = NotesAction;

    fn name(&self) -> &'static str {
        "Ledge notes"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, NotesAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        self.draw_list(ui, Rect::new(area.x, area.y, LIST, area.height))?;
        let left = area.x + LIST + COLUMN_GAP;
        let width = area.right() - left;
        let foot = Rect::new(left, area.bottom() - FOOT, width, FOOT);
        let editor = Rect::new(left, area.y, width, foot.y - GAP - area.y);
        self.draw_editor(ui, editor)?;
        self.draw_foot(ui, foot)
    }

    fn act(&mut self, action: NotesAction, gesture: Gesture) -> Response {
        match action {
            NotesAction::Search => return self.search(gesture),
            NotesAction::Text => return self.write(gesture),
            NotesAction::Title if self.title.apply(gesture) => return Response::Redraw,
            NotesAction::Title => return Response::Ignored,
            _ if gesture != Gesture::Click => return Response::Ignored,
            NotesAction::ToggleShelf => {
                self.show_shelf(match self.shelf {
                    Shelf::Notes => Shelf::Notebooks,
                    Shelf::Notebooks => Shelf::Notes,
                });
            }
            NotesAction::Row(index) => return self.open_row(index),
            NotesAction::ToggleCheck(line) => return self.toggle_check(line),
            NotesAction::New => return self.create(),
            NotesAction::Delete => return self.delete(),
            NotesAction::NewNotebook => return self.create_notebook(),
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.control_character() == Some('N') {
            return self.create();
        }
        match press.key {
            Key::Enter if self.shelf == Shelf::Notebooks && self.is_searching() => {
                self.create_notebook()
            }
            Key::Enter => {
                self.keep_title();
                Response::Redraw
            }
            _ => Response::Ignored,
        }
    }

    fn scroll(&mut self, point: Point, steps: f32) -> Response {
        let scroll = if point.x < PADDING + LIST {
            &mut self.list
        } else {
            &mut self.page
        };
        if scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let (revision, opening) = (self.notes.revision.get(), self.notes.opening.get());
        if opening != self.opening {
            self.take_note();
        } else if self.has_new_title() {
            self.take_title();
        }
        let has_changed = revision != self.revision;
        self.revision = revision;
        self.opening = opening;
        has_changed
    }
}

impl Drop for NotesView {
    fn drop(&mut self) {
        self.keep_title();
        self.notes.ask(NotesRequest::Flush);
    }
}
