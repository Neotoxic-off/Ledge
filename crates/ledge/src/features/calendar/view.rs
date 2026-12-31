//! The calendar panel: the month on the left, the day on the right, and one field to add to it.

mod draw;

use std::rc::Rc;

use jiff::civil::{Date, DateTime};
use jiff::{Span, ToSpan, ZonedDateTime};
use ledge_core::agenda::ItemId;
use ledge_win::Result;
use ledge_win::canvas::Rect;
use ledge_win::surface::{Key, KeyPress};

use super::entry::understand;
use super::month::MONTH_WIDTH;
use super::{Editor, EditorAction, Planner};
use crate::panel::{KeyHint, PanelSize, Response, View};
use crate::ui::{Gesture, Point, Scroll, TextField, Ui};

const SIZE: PanelSize = PanelSize {
    width: 760.0,
    height: 480.0,
};
const PADDING: f32 = 16.0;
const COLUMN_GAP: f32 = 24.0;
const GAP: f32 = 8.0;
const FIELD: f32 = 44.0;
const NOTE: f32 = 32.0;

const KEYS: &[KeyHint] = &[
    KeyHint::new("Enter", "Add what is typed, or keep the change"),
    KeyHint::new("Up, Down", "A week earlier or later"),
    KeyHint::new("Page Up, Down", "Another month"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarAction {
    Entry,
    Add,
    Previous,
    Next,
    Today,
    Day(Date),
    Toggle(ItemId),
    Edit(ItemId),
    Editor(EditorAction),
    Remove(ItemId),
    /// Brings back what was just deleted.
    Restore,
    Dismiss(ItemId),
}

pub struct CalendarView {
    planner: Rc<Planner>,
    now: DateTime,
    /// The first day of the month on display.
    month: Date,
    selected: Date,
    entry: TextField,
    /// Takes the place of the entry while an item changes.
    editor: Editor,
    hours: Scroll,
    rows: Scroll,
    /// Where the rows were last drawn, for the wheel.
    rows_area: Rect,
    /// The hours must show the useful part of the day at the next drawing.
    must_place_hours: bool,
    revision: u32,
}

impl CalendarView {
    pub fn new(planner: Rc<Planner>, now: DateTime) -> Self {
        Self {
            revision: planner.revision(),
            editor: Editor::new(Rc::clone(&planner)),
            planner,
            now,
            month: now.date().first_of_month(),
            selected: now.date(),
            entry: TextField::default(),
            hours: Scroll::default(),
            rows: Scroll::default(),
            rows_area: Rect::default(),
            must_place_hours: true,
        }
    }

    /// Returns `Ignored` at the ends of the calendar, or when nothing changes.
    fn go_to(&mut self, day: Date) -> Response {
        let month = day.first_of_month();
        if (day, month) == (self.selected, self.month) {
            return Response::Ignored;
        }
        self.selected = day;
        self.month = month;
        self.must_place_hours = true;
        Response::Redraw
    }

    fn move_by(&mut self, span: Span) -> Response {
        match self.selected.checked_add(span) {
            Ok(day) => self.go_to(day),
            Err(_) => Response::Ignored,
        }
    }

    fn add(&mut self) -> Response {
        let Ok(draft) = understand(self.entry.text(), self.now, self.selected) else {
            return Response::Ignored;
        };
        let day = draft.schedule.date;
        self.planner.add(draft);
        self.entry.clear();
        self.go_to(day);
        Response::Redraw
    }

    fn apply(&mut self, action: CalendarAction) -> Response {
        match action {
            CalendarAction::Entry | CalendarAction::Editor(_) => return Response::Ignored,
            CalendarAction::Add => return self.add(),
            CalendarAction::Previous => return self.move_by(-1.month()),
            CalendarAction::Next => return self.move_by(1.month()),
            CalendarAction::Today => return self.go_to(self.now.date()),
            CalendarAction::Day(day) => return self.go_to(day),
            CalendarAction::Toggle(id) => self.planner.toggle_task(id, self.selected),
            CalendarAction::Edit(id) => self.editor.open(id),
            CalendarAction::Remove(id) => {
                self.editor.forget(id);
                self.planner.remove(id);
            }
            CalendarAction::Restore => self.planner.restore(),
            CalendarAction::Dismiss(id) => self.planner.dismiss(id),
        }
        Response::Redraw
    }
}

impl View for CalendarView {
    type Action = CalendarAction;

    fn name(&self) -> &'static str {
        "Ledge calendar"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, CalendarAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        let foot = NOTE + GAP + FIELD;
        let entry = Rect::new(area.x, area.bottom() - foot, area.width, foot);
        self.draw_entry(ui, entry)?;
        let height = area.height - foot - GAP;
        let left = Rect::new(area.x, area.y, MONTH_WIDTH, height);
        self.draw_left(ui, left)?;
        let start = left.right() + COLUMN_GAP;
        let right = Rect::new(start, area.y, area.right() - start, height);
        self.draw_day(ui, right)
    }

    fn act(&mut self, action: CalendarAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (CalendarAction::Editor(part), _) => self.editor.act(part, gesture, self.now),
            (CalendarAction::Entry, _) => {
                if self.entry.apply(gesture) {
                    Response::Redraw
                } else {
                    Response::Ignored
                }
            }
            (_, Gesture::Click) => self.apply(action),
            _ => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Up => self.move_by(-1.week()),
            Key::Down => self.move_by(1.week()),
            Key::Left => self.move_by(-1.day()),
            Key::Right => self.move_by(1.day()),
            Key::PageUp => self.move_by(-1.month()),
            Key::PageDown => self.move_by(1.month()),
            Key::Enter if self.editor.is_open() => self.editor.save(self.now),
            Key::Enter => self.add(),
            Key::Escape if self.editor.close() => Response::Redraw,
            _ => Response::Ignored,
        }
    }

    fn type_character(&mut self, character: char) -> Response {
        let field = if self.editor.is_open() {
            CalendarAction::Editor(EditorAction::Title)
        } else {
            CalendarAction::Entry
        };
        self.act(field, Gesture::Type(character))
    }

    fn scroll(&mut self, point: Point, steps: f32) -> Response {
        if point.x < PADDING + MONTH_WIDTH {
            let months = if steps > 0.0 { -1 } else { 1 };
            return self.move_by(months.months());
        }
        let has_moved = if point.is_in(self.rows_area) {
            self.rows.turn(steps)
        } else {
            self.hours.turn(steps)
        };
        if has_moved {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let now = ZonedDateTime::now().datetime();
        let minute = |time: DateTime| (time.date(), time.hour(), time.minute());
        let has_changed =
            minute(now) != minute(self.now) || self.revision != self.planner.revision();
        self.now = now;
        self.revision = self.planner.revision();
        has_changed
    }
}
