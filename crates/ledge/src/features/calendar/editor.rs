//! The fields that change an item where it is: its title, its date and its time.

use std::rc::Rc;

use jiff::civil::DateTime;
use ledge_core::agenda::{Item, ItemId};
use ledge_win::{Result, canvas::Rect};

use super::{
    Planner,
    change::{Refusal, changed, written},
    entry::{Draft, describe},
};
use crate::{
    panel::Response,
    ui::{Gesture, Slot, TextField, TextRole, Ui},
};

const NOTE: f32 = 32.0;
const FIELD: f32 = 44.0;
const GAP: f32 = 8.0;
const WHEN: f32 = 176.0;
const BUTTON: f32 = 76.0;
/// From this width on, everything fits on one line.
const WIDE: f32 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorAction {
    Title,
    When,
    Save,
    Cancel,
}

/// The item being changed.
struct Edited {
    id: ItemId,
    item: Item,
    title: TextField,
    when: TextField,
}

/// The fields that change an item, shared by the calendar and the day.
pub struct Editor {
    planner: Rc<Planner>,
    edited: Option<Edited>,
    must_focus: bool,
}

impl Editor {
    pub const fn new(planner: Rc<Planner>) -> Self {
        Self {
            planner,
            edited: None,
            must_focus: false,
        }
    }

    pub const fn is_open(&self) -> bool {
        self.edited.is_some()
    }

    pub fn open(&mut self, id: ItemId) {
        let agenda = self.planner.agenda();
        self.edited = agenda.get(id).map(|item| Edited {
            id,
            item: item.clone(),
            title: TextField::new(&item.title),
            when: TextField::new(&written(&item.schedule)),
        });
        self.must_focus = true;
    }

    /// Returns whether something was being changed.
    pub fn close(&mut self) -> bool {
        self.edited.take().is_some()
    }

    /// The item was deleted.
    pub fn forget(&mut self, id: ItemId) {
        self.edited.take_if(|edited| edited.id == id);
    }

    pub fn act(&mut self, action: EditorAction, gesture: Gesture, now: DateTime) -> Response {
        let Some(edited) = &mut self.edited else {
            return Response::Ignored;
        };
        let has_changed = match (action, gesture) {
            (EditorAction::Title, _) => edited.title.apply(gesture),
            (EditorAction::When, _) => edited.when.apply(gesture),
            (EditorAction::Save, Gesture::Click) => return self.save(now),
            (EditorAction::Cancel, Gesture::Click) => self.close(),
            (EditorAction::Save | EditorAction::Cancel, _) => false,
        };
        if has_changed {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    /// Keeps the change. While something is wrong the fields stay, and say what.
    pub fn save(&mut self, now: DateTime) -> Response {
        let Some(edited) = &self.edited else {
            return Response::Ignored;
        };
        // It may have rung, or been ticked, since the fields opened.
        let current = self.planner.agenda().get(edited.id).cloned();
        if let Some(current) = current {
            let Ok(latest) = edited.result(&current, now) else {
                return Response::Ignored;
            };
            self.planner.change(edited.id, |item| *item = latest);
        }
        self.edited = None;
        Response::Redraw
    }

    /// The height that the fields need in this width.
    pub fn height_in(width: f32) -> f32 {
        let line = GAP + FIELD;
        let lines = if width < WIDE { 2.0 * line } else { line };
        NOTE + lines
    }

    pub fn draw<A>(
        &mut self,
        ui: &mut Ui<'_, '_, A>,
        area: Rect,
        now: DateTime,
        wrap: impl Fn(EditorAction) -> A,
    ) -> Result<()> {
        let Some(edited) = &mut self.edited else {
            return Ok(());
        };
        if std::mem::take(&mut self.must_focus) {
            ui.focus_next();
        }
        let places = Places::in_area(area);
        let title = Slot {
            area: places.title,
            name: "Title",
            action: wrap(EditorAction::Title),
        };
        ui.field(title, &mut edited.title, "Title")?;
        let when = Slot {
            area: places.when,
            name: "Date and time",
            action: wrap(EditorAction::When),
        };
        ui.field(when, &mut edited.when, "tomorrow 15:00-16:30")?;
        ui.main_button(Slot {
            area: places.save,
            name: "Save",
            action: wrap(EditorAction::Save),
        })?;
        ui.button(Slot {
            area: places.cancel,
            name: "Cancel",
            action: wrap(EditorAction::Cancel),
        })?;
        let note = match edited.result(&edited.item, now) {
            Ok(item) => describe(&Draft {
                title: item.title,
                schedule: item.schedule,
                kind: item.kind,
            }),
            Err(refusal) => refusal.sentence(),
        };
        let line = Rect::new(area.x, area.y, area.width, NOTE);
        ui.text(&note, line, TextRole::Label)
    }
}

struct Places {
    title: Rect,
    when: Rect,
    save: Rect,
    cancel: Rect,
}

impl Places {
    fn in_area(area: Rect) -> Self {
        let top = area.bottom() - FIELD;
        let cancel = Rect::new(area.right() - BUTTON, top, BUTTON, FIELD);
        let save = Rect::new(cancel.x - GAP - BUTTON, top, BUTTON, FIELD);
        let end = save.x - GAP;
        let (title, left) = if area.width < WIDE {
            let above = Rect::new(area.x, top - GAP - FIELD, area.width, FIELD);
            (above, area.x)
        } else {
            let left = end - WHEN;
            (Rect::new(area.x, top, left - GAP - area.x, FIELD), left)
        };
        Self {
            title,
            when: Rect::new(left, top, end - left, FIELD),
            save,
            cancel,
        }
    }
}

impl Edited {
    /// What `current` becomes. A date that was not touched stays the one of `current`.
    fn result(&self, current: &Item, now: DateTime) -> std::result::Result<Item, Refusal> {
        let is_date_kept = self.when.text().trim() == written(&self.item.schedule);
        let kept_date = written(&current.schedule);
        let when = if is_date_kept {
            &kept_date
        } else {
            self.when.text()
        };
        changed(current, self.title.text(), when, now)
    }
}
