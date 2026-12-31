//! How the calendar panel is drawn.

use ledge_win::Result;
use ledge_win::canvas::{Align, Rect};

use super::super::entry::{describe, understand};
use super::super::free::describe_day;
use super::super::month::{MONTH_HEIGHT, MonthDays, draw_month};
use super::super::timeline::{DAY_HEIGHT, HOUR, draw_timeline, top_of};
use super::super::{RowActions, draw_deleted, draw_item, draw_notice, untimed_on};
use super::{CalendarAction, CalendarView, FIELD, GAP, NOTE};
use crate::ui::{Rows, Slot, TextRole, Ui};

const MORNING: f32 = 8.0 * HOUR;
/// More rows than this scroll.
const VISIBLE_ROWS: f32 = 3.0;
const VISIBLE_NOTICES: usize = 2;
const HINT: &str = "Dentist tomorrow 15:00-16:30";
const BUTTON: f32 = 120.0;
const TITLE: f32 = 28.0;
const ROW: f32 = 36.0;
const FREE: f32 = 20.0;

impl CalendarView {
    pub(super) fn draw_entry(
        &mut self,
        ui: &mut Ui<'_, '_, CalendarAction>,
        area: Rect,
    ) -> Result<()> {
        if self.editor.is_open() {
            return self.editor.draw(ui, area, self.now, CalendarAction::Editor);
        }
        let field = Rect::new(
            area.x,
            area.bottom() - FIELD,
            area.width - BUTTON - GAP,
            FIELD,
        );
        ui.field(
            Slot {
                area: field,
                name: "Add an event, something to do, an alarm or a bill",
                action: CalendarAction::Entry,
            },
            &mut self.entry,
            HINT,
        )?;
        ui.main_button(Slot {
            area: Rect::new(field.right() + GAP, field.y, BUTTON, FIELD),
            name: "Add",
            action: CalendarAction::Add,
        })?;
        let note = Rect::new(area.x, area.y, area.width, NOTE);
        self.draw_note(ui, note)
    }

    /// What was understood, or what was deleted.
    fn draw_note(&self, ui: &mut Ui<'_, '_, CalendarAction>, note: Rect) -> Result<()> {
        if !self.entry.text().trim().is_empty() {
            let line = match understand(self.entry.text(), self.now, self.selected) {
                Ok(draft) => describe(&draft),
                Err(error) => error.to_string(),
            };
            return ui.text(&line, note, TextRole::Label);
        }
        let Some(title) = self.planner.removed_title() else {
            return Ok(());
        };
        draw_deleted(ui, note, &title, CalendarAction::Restore)
    }

    pub(super) fn draw_left(&self, ui: &mut Ui<'_, '_, CalendarAction>, area: Rect) -> Result<()> {
        let agenda = self.planner.agenda();
        let days = MonthDays {
            month: self.month,
            today: self.now.date(),
            selected: self.selected,
        };
        draw_month(ui, area, days, &agenda)?;
        let totals: Vec<String> = agenda
            .monthly_totals()
            .iter()
            .map(ToString::to_string)
            .collect();
        if totals.is_empty() {
            return Ok(());
        }
        let below = Rect::new(area.x, area.y + MONTH_HEIGHT, area.width, TITLE);
        let line = format!("Bills and subscriptions: {} a month", totals.join(" + "));
        ui.note(&line, below, Align::Left)
    }

    pub(super) fn draw_day(
        &mut self,
        ui: &mut Ui<'_, '_, CalendarAction>,
        area: Rect,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let title = self.selected.strftime("%A %-d %B").to_string();
        ui.text(&title, rows.row(TITLE), TextRole::BodyStrong)?;
        let free = self.planner.agenda().free_on(self.selected, self.now);
        if let Some(line) = describe_day(&free, self.selected, self.now) {
            ui.note(&line, rows.row(FREE), Align::Left)?;
        }
        for notice in self.planner.notices().iter().rev().take(VISIBLE_NOTICES) {
            draw_notice(
                ui,
                rows.row(ROW),
                notice,
                CalendarAction::Dismiss(notice.id),
            )?;
        }
        let rest = rows.rest();
        let rows_height = self.draw_untimed(ui, rest)?;
        let hours = Rect::new(rest.x, rest.y, rest.width, rest.height - rows_height);
        self.draw_hours(ui, hours)
    }

    /// Draws what has no time at the bottom of an area, and returns the height it takes.
    fn draw_untimed(&mut self, ui: &mut Ui<'_, '_, CalendarAction>, area: Rect) -> Result<f32> {
        let untimed = untimed_on(&self.planner.agenda(), self.selected, self.now.date());
        let content: f32 = untimed.iter().map(|_| ROW).sum();
        let height = content.min(VISIBLE_ROWS * ROW);
        self.rows_area = Rect::new(area.x, area.bottom() - height, area.width, height);
        ui.scrolled(self.rows_area, content, &mut self.rows, |ui, place| {
            let mut rows = Rows::new(place, 0.0);
            untimed.iter().try_for_each(|(id, item)| {
                let actions = RowActions {
                    toggle: CalendarAction::Toggle(*id),
                    edit: CalendarAction::Edit(*id),
                    remove: CalendarAction::Remove(*id),
                };
                draw_item(ui, rows.row(ROW), item, actions)
            })
        })?;
        Ok(if untimed.is_empty() {
            0.0
        } else {
            height + GAP
        })
    }

    fn draw_hours(&mut self, ui: &mut Ui<'_, '_, CalendarAction>, area: Rect) -> Result<()> {
        let now = (self.selected == self.now.date()).then(|| self.now.time());
        if self.must_place_hours {
            let top = now.map_or(MORNING, |time| (top_of(time) - HOUR).max(0.0));
            self.hours.fit(area.height, DAY_HEIGHT);
            self.hours.reveal(top, area.height);
            self.must_place_hours = false;
        }
        let agenda = self.planner.agenda();
        let day = (&*agenda, self.selected);
        ui.scrolled(area, DAY_HEIGHT, &mut self.hours, |ui, place| {
            draw_timeline(ui, place, day, self.now)
        })
    }
}
