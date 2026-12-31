//! The panel of the day.

use std::rc::Rc;

use jiff::{ZonedDateTime, civil::DateTime};
use ledge_core::{
    agenda::{Item, ItemId},
    settings::Feature,
    timer::format_remaining,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use crate::{
    features::{
        PanelKind,
        calendar::{
            Editor, EditorAction, Planner, RowActions, describe_next, draw_delete, draw_deleted,
            draw_item, draw_notice, untimed_on,
        },
        outbox::{Outbox, Request},
        timer::Timers,
    },
    panel::{KeyHint, PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const SIZE: PanelSize = PanelSize {
    width: 400.0,
    height: 480.0,
};
const PADDING: f32 = 20.0;
const GAP: f32 = 8.0;
const TITLE: f32 = 36.0;
const ROW: f32 = 40.0;
const TIME: f32 = 56.0;
const BUTTON: f32 = 44.0;
const DELETE: f32 = 32.0;
const FREE: f32 = 20.0;
const VISIBLE_NOTICES: usize = 3;
const KEYS: &[KeyHint] = &[KeyHint::new("Enter", "Keep the change")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayAction {
    Toggle(ItemId),
    Edit(ItemId),
    Editor(EditorAction),
    Remove(ItemId),
    /// Brings back what was just deleted.
    Restore,
    Dismiss(ItemId),
    Open(PanelKind),
}

/// What the page is made of.
pub struct DaySources {
    pub planner: Rc<Planner>,
    pub timers: Rc<Timers>,
    pub preferences: Rc<Preferences>,
    pub outbox: Rc<Outbox>,
}

pub struct DayView {
    sources: DaySources,
    now: DateTime,
    list: Scroll,
    editor: Editor,
    /// Something was deleted here, and can come back.
    has_removed: bool,
    revision: u32,
}

impl DayView {
    pub fn new(sources: DaySources, now: DateTime) -> Self {
        Self {
            revision: sources.planner.revision(),
            editor: Editor::new(Rc::clone(&sources.planner)),
            has_removed: false,
            sources,
            now,
            list: Scroll::default(),
        }
    }

    fn has_calendar(&self) -> bool {
        let preferences = self.sources.preferences.get();
        preferences.feature(Feature::Calendar).is_on()
    }

    /// What is still to come today, first in time first.
    fn next(&self) -> Vec<(ItemId, Item)> {
        let agenda = self.sources.planner.agenda();
        let mut next: Vec<(ItemId, Item)> = agenda
            .on_day(self.now.date())
            .filter(|(_, item)| item.switch.is_on())
            .filter(|(_, item)| {
                item.schedule
                    .time
                    .is_some_and(|time| time >= self.now.time())
            })
            .map(|(id, item)| (id, item.clone()))
            .collect();
        next.sort_by_key(|(_, item)| item.schedule.time);
        next
    }

    fn draw_list(&mut self, ui: &mut Ui<'_, '_, DayAction>, area: Rect) -> Result<()> {
        let (next, tasks) = if self.has_calendar() {
            let today = self.now.date();
            let tasks = untimed_on(&self.sources.planner.agenda(), today, today);
            (self.next(), tasks)
        } else {
            (Vec::new(), Vec::new())
        };
        if next.is_empty() && tasks.is_empty() {
            return ui.paragraph("Nothing left today. Add something in the calendar.", area);
        }
        let content = next.iter().chain(&tasks).map(|_| ROW).sum();
        ui.scrolled(area, content, &mut self.list, |ui, place| {
            let mut rows = Rows::new(place, 0.0);
            for (id, item) in &next {
                draw_timed(ui, rows.row(ROW), (*id, item))?;
            }
            tasks.iter().try_for_each(|(id, item)| {
                let actions = RowActions {
                    toggle: DayAction::Toggle(*id),
                    edit: DayAction::Edit(*id),
                    remove: DayAction::Remove(*id),
                };
                draw_item(ui, rows.row(ROW), item, actions)
            })
        })
    }

    fn removed_title(&self) -> Option<String> {
        let title = self.sources.planner.removed_title();
        title.filter(|_| self.has_removed)
    }

    fn foot_height(&self, width: f32) -> f32 {
        if self.editor.is_open() {
            Editor::height_in(width)
        } else if self.removed_title().is_some() {
            ROW + GAP + BUTTON
        } else {
            BUTTON
        }
    }

    /// The fields of what is being changed, else what was deleted and the way to the calendar.
    fn draw_foot(&mut self, ui: &mut Ui<'_, '_, DayAction>, area: Rect) -> Result<()> {
        if self.editor.is_open() {
            return self.editor.draw(ui, area, self.now, DayAction::Editor);
        }
        if let Some(title) = self.removed_title() {
            let line = Rect::new(area.x, area.y, area.width, ROW);
            draw_deleted(ui, line, &title, DayAction::Restore)?;
        }
        ui.main_button(Slot {
            area: Rect::new(area.x, area.bottom() - BUTTON, area.width, BUTTON),
            name: "Open the calendar",
            action: DayAction::Open(PanelKind::Calendar),
        })
    }
}

impl View for DayView {
    type Action = DayAction;

    fn name(&self) -> &'static str {
        "Ledge your day"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, DayAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        let mut rows = Rows::new(area, GAP);
        let date = self.now.strftime("%A %-d %B").to_string();
        ui.text(&date, rows.row(TITLE), TextRole::Title)?;
        let notices = self.sources.planner.notices();
        // The notices and the fields of a change need the room first.
        if self.has_calendar()
            && notices.is_empty()
            && !self.editor.is_open()
            && let Some(line) = describe_next(&self.sources.planner.agenda(), self.now)
        {
            ui.note(&line, rows.row(FREE), Align::Left)?;
        }
        for notice in notices.iter().rev().take(VISIBLE_NOTICES) {
            draw_notice(ui, rows.row(ROW), notice, DayAction::Dismiss(notice.id))?;
        }
        if let Some(left) = self.sources.timers.remaining() {
            ui.button(Slot {
                area: rows.row(ROW),
                name: &format!("Timer: {} left", format_remaining(left)),
                action: DayAction::Open(PanelKind::Timer),
            })?;
        }
        let rest = rows.rest();
        if !self.has_calendar() {
            return self.draw_list(ui, rest);
        }
        let height = self.foot_height(rest.width);
        let foot = Rect::new(rest.x, rest.bottom() - height, rest.width, height);
        let list = Rect::new(rest.x, rest.y, rest.width, foot.y - GAP - rest.y);
        self.draw_list(ui, list)?;
        self.draw_foot(ui, foot)
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn act(&mut self, action: DayAction, gesture: Gesture) -> Response {
        if let DayAction::Editor(part) = action {
            return self.editor.act(part, gesture, self.now);
        }
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        let planner = &self.sources.planner;
        match action {
            DayAction::Toggle(id) => planner.toggle_task(id, self.now.date()),
            DayAction::Edit(id) => self.editor.open(id),
            DayAction::Editor(_) => return Response::Ignored,
            DayAction::Remove(id) => {
                self.editor.forget(id);
                planner.remove(id);
                self.has_removed = true;
            }
            DayAction::Restore => {
                planner.restore();
                self.has_removed = false;
            }
            DayAction::Dismiss(id) => planner.dismiss(id),
            DayAction::Open(panel) => {
                self.sources.outbox.push(Request::Open(panel));
                return Response::Close;
            }
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Enter => self.editor.save(self.now),
            Key::Escape if self.editor.close() => Response::Redraw,
            _ => Response::Ignored,
        }
    }

    fn type_character(&mut self, character: char) -> Response {
        let title = DayAction::Editor(EditorAction::Title);
        self.act(title, Gesture::Type(character))
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.list.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let now = ZonedDateTime::now().datetime();
        let revision = self.sources.planner.revision();
        let is_same_minute = (now.date(), now.hour(), now.minute())
            == (self.now.date(), self.now.hour(), self.now.minute());
        let has_changed = revision != self.revision || !is_same_minute;
        self.now = now;
        self.revision = revision;
        has_changed || self.sources.timers.remaining().is_some()
    }
}

fn draw_timed(
    ui: &mut Ui<'_, '_, DayAction>,
    row: Rect,
    (id, item): (ItemId, &Item),
) -> Result<()> {
    let time = item.schedule.time.unwrap_or_default();
    let place = Rect::new(row.x, row.y, TIME, row.height);
    ui.text(&time.strftime("%H:%M").to_string(), place, TextRole::Strong)?;
    let delete = Rect::new(row.right() - DELETE, row.y, DELETE, row.height);
    ui.region(Slot {
        area: Rect::new(row.x, row.y, delete.x - row.x, row.height),
        name: &format!("Change {}", item.title),
        action: DayAction::Edit(id),
    });
    let title = Rect::new(place.right(), row.y, delete.x - place.right(), row.height);
    ui.text(&item.title, title, TextRole::Label)?;
    draw_delete(ui, delete, &item.title, DayAction::Remove(id))
}
