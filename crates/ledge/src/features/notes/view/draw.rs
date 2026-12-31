//! How the notes panel is drawn.

use ledge_win::Result;
use ledge_win::canvas::{Align, Rect};

use super::super::list::{Entry, ListRow};
use super::{GAP, NotesAction, NotesView, Shelf};
use crate::ui::{Rows, Slot, TextRole, Ui};

const TITLE: f32 = 36.0;
const FIELD: f32 = 40.0;
const ROW: f32 = 56.0;
const MAIN: f32 = 120.0;
const DELETE: f32 = 88.0;
const DOWN_ICON: char = '\u{E70D}';

impl NotesView {
    pub(super) fn draw_list(&mut self, ui: &mut Ui<'_, '_, NotesAction>, area: Rect) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let head = rows.row(TITLE);
        let field = rows.row(FIELD);
        // The field is the first control: it has the keyboard when the panel opens.
        self.draw_query(ui, field)?;
        self.draw_shelf_title(ui, head)?;
        if self.shelf == Shelf::Notebooks && self.is_searching() {
            ui.button(Slot {
                area: rows.row(FIELD),
                name: "Add this notebook",
                action: NotesAction::NewNotebook,
            })?;
        }
        let state = self.notes.state();
        let shown = self.rows(&state);
        let place = rows.rest();
        if shown.is_empty() {
            let line = if self.is_searching() {
                "Nothing found."
            } else {
                "No note here. Choose New note."
            };
            return ui.paragraph(line, place);
        }
        let opened = state
            .opened
            .as_ref()
            .map(|note| Entry::Note(note.id.clone()));
        let content = shown.iter().map(|_| ROW).sum();
        ui.scrolled(place, content, &mut self.list, |ui, list| {
            let mut lines = Rows::new(list, 0.0);
            shown.iter().enumerate().try_for_each(|(index, row)| {
                let is_open = opened.as_ref() == Some(&row.entry);
                draw_row(ui, lines.row(ROW), (index, row), is_open)
            })
        })
    }

    /// The field that searches the notes, or names a new notebook.
    fn draw_query(&mut self, ui: &mut Ui<'_, '_, NotesAction>, area: Rect) -> Result<()> {
        let (name, hint) = match self.shelf {
            Shelf::Notebooks => ("Name of a new notebook", "New notebook"),
            Shelf::Notes => ("Search in the notes", "Search"),
        };
        let slot = Slot {
            area,
            name,
            action: NotesAction::Search,
        };
        ui.field(slot, &mut self.query, hint)
    }

    fn draw_shelf_title(&self, ui: &mut Ui<'_, '_, NotesAction>, area: Rect) -> Result<()> {
        let title = match (&self.notebook, self.shelf) {
            (_, Shelf::Notebooks) => "Notebooks",
            (Some(name), Shelf::Notes) => name.as_str(),
            (None, Shelf::Notes) => "All notes",
        };
        let text = Rect::new(area.x, area.y, area.width - TITLE, area.height);
        ui.text(title, text, TextRole::BodyStrong)?;
        ui.icon(
            DOWN_ICON,
            Rect::new(text.right(), area.y, TITLE, area.height),
        )?;
        ui.region(Slot {
            area,
            name: "Choose a notebook",
            action: NotesAction::ToggleShelf,
        });
        Ok(())
    }

    pub(super) fn draw_editor(
        &mut self,
        ui: &mut Ui<'_, '_, NotesAction>,
        area: Rect,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let head = rows.row(TITLE);
        if self.notes.state().opened.is_none() {
            return ui.paragraph("Choose a note, or make a new one.", rows.rest());
        }
        if std::mem::take(&mut self.must_focus_title) {
            ui.focus_next();
        }
        ui.styled_field(
            Slot {
                area: head,
                name: "Title of the note",
                action: NotesAction::Title,
            },
            &mut self.title,
            "Title",
            TextRole::Title,
        )?;
        ui.editor(
            Slot {
                area: rows.rest(),
                name: "Text of the note",
                action: NotesAction::Text,
            },
            &mut self.text,
            &mut self.page,
            NotesAction::ToggleCheck,
        )
    }

    pub(super) fn draw_foot(&self, ui: &mut Ui<'_, '_, NotesAction>, area: Rect) -> Result<()> {
        let main = Rect::new(area.right() - MAIN, area.y, MAIN, area.height);
        let delete = Rect::new(main.x - GAP - DELETE, area.y, DELETE, area.height);
        let state = self.notes.state();
        let status = Rect::new(area.x, area.y, delete.x - GAP - area.x, area.height);
        ui.note(&state.status_line(), status, Align::Left)?;
        if state.opened.is_some() {
            ui.danger_button(Slot {
                area: delete,
                name: "Delete",
                action: NotesAction::Delete,
            })?;
        }
        ui.main_button(Slot {
            area: main,
            name: "New note",
            action: NotesAction::New,
        })
    }
}

fn draw_row(
    ui: &mut Ui<'_, '_, NotesAction>,
    area: Rect,
    (index, row): (usize, &ListRow),
    is_open: bool,
) -> Result<()> {
    let slot = Slot {
        area,
        name: &row.title,
        action: NotesAction::Row(index),
    };
    ui.choice(slot, is_open);
    let inner = area.inset(GAP);
    let half = inner.height / 2.0;
    ui.text(
        &row.title,
        Rect::new(inner.x, inner.y, inner.width, half),
        TextRole::Strong,
    )?;
    let below = Rect::new(inner.x, inner.y + half, inner.width, half);
    ui.note(&row.detail, below, Align::Left)
}
