//! The month: six weeks of days, with a mark for what each one holds.

use jiff::{ToSpan, civil::Date};
use ledge_core::agenda::Agenda;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::view::CalendarAction;
use crate::ui::{Slot, TextRole, Ui};

const CELL: f32 = 40.0;
const DAYS_PER_WEEK: u8 = 7;
const WEEKS: u8 = 6;
const HEADER: f32 = 40.0;
const WEEKDAYS: f32 = 28.0;
const BUTTON: f32 = 32.0;
const DAY_INSET: f32 = 3.0;
const MARK_WIDTH: f32 = 6.0;
const MARK_HEIGHT: f32 = 2.0;
const MARK_GAP: f32 = 2.0;
const MARK_BOTTOM: f32 = 8.0;
const MAX_MARKS: u8 = 3;
const OUTLINE: f32 = 1.5;
const PREVIOUS_ICON: char = '\u{E76B}';
const NEXT_ICON: char = '\u{E76C}';
const WEEKDAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub const MONTH_WIDTH: f32 = 280.0;
pub const MONTH_HEIGHT: f32 = HEADER + WEEKDAYS + 240.0;

/// The days that look different from the others.
#[derive(Debug, Clone, Copy)]
pub struct MonthDays {
    /// The first day of the month on display.
    pub month: Date,
    pub today: Date,
    pub selected: Date,
}

pub fn draw_month(
    ui: &mut Ui<'_, '_, CalendarAction>,
    area: Rect,
    days: MonthDays,
    agenda: &Agenda,
) -> Result<()> {
    draw_header(ui, area, days.month)?;
    for (name, column) in WEEKDAY_NAMES.iter().zip(0..) {
        let place = Rect::new(cell(area, column, 0).x, area.y + HEADER, CELL, WEEKDAYS);
        ui.note(name, place, Align::Center)?;
    }
    for (day, place) in days_of(days.month, area) {
        draw_day(ui, (day, place), days)?;
        draw_marks(ui, place, agenda.on_day(day).count(), day == days.today);
    }
    Ok(())
}

fn draw_header(ui: &mut Ui<'_, '_, CalendarAction>, area: Rect, month: Date) -> Result<()> {
    let title = Rect::new(area.x, area.y, area.width - 2.0 * BUTTON, BUTTON);
    let text = Rect::new(title.x + DAY_INSET, title.y, title.width, title.height);
    ui.text(&month.strftime("%B %Y").to_string(), text, TextRole::Title)?;
    ui.region(Slot {
        area: title,
        name: "Go to today",
        action: CalendarAction::Today,
    });
    let buttons = [
        ("Previous month", CalendarAction::Previous, PREVIOUS_ICON),
        ("Next month", CalendarAction::Next, NEXT_ICON),
    ];
    let mut left = title.right();
    for (name, action, glyph) in buttons {
        let slot = Slot {
            area: Rect::new(left, area.y, BUTTON, BUTTON),
            name,
            action,
        };
        left += BUTTON;
        ui.icon_button(slot, glyph)?;
    }
    Ok(())
}

fn draw_day(
    ui: &mut Ui<'_, '_, CalendarAction>,
    (day, place): (Date, Rect),
    days: MonthDays,
) -> Result<()> {
    let (canvas, theme) = (ui.canvas, ui.theme);
    let inside = place.inset(DAY_INSET);
    let is_today = day == days.today;
    let is_selected = day == days.selected;
    let radius = inside.height / 2.0;
    match (is_today, is_selected) {
        (true, _) => canvas.fill(inside, radius, theme.accent),
        (false, true) => canvas.stroke(inside, radius, OUTLINE, theme.accent),
        (false, false) => {}
    }
    let (role, color) = if is_today {
        (TextRole::Strong, theme.on_accent)
    } else if day.first_of_month() == days.month {
        (TextRole::Label, theme.text)
    } else {
        (TextRole::Label, theme.faint)
    };
    canvas.text(
        &day.day().to_string(),
        place,
        &role.style(color, Align::Center),
    )?;
    let slot = Slot {
        area: inside,
        name: &day.strftime("%A %-d %B").to_string(),
        action: CalendarAction::Day(day),
    };
    ui.round_choice(slot, is_selected);
    Ok(())
}

/// One dash for one item, up to three.
fn draw_marks(ui: &Ui<'_, '_, CalendarAction>, place: Rect, count: usize, is_today: bool) {
    let count = u8::try_from(count).unwrap_or(MAX_MARKS).min(MAX_MARKS);
    let color = if is_today {
        ui.theme.on_accent
    } else {
        ui.theme.accent
    };
    let step = MARK_WIDTH + MARK_GAP;
    let width = f32::from(count) * step - MARK_GAP;
    let first = place.x + (CELL - width) / 2.0;
    for index in 0..count {
        let left = first + f32::from(index) * step;
        let mark = Rect::new(left, place.bottom() - MARK_BOTTOM, MARK_WIDTH, MARK_HEIGHT);
        ui.canvas.fill(mark, MARK_HEIGHT / 2.0, color);
    }
}

/// The six weeks that cover a month, Monday first, with the place of each day.
fn days_of(month: Date, area: Rect) -> impl Iterator<Item = (Date, Rect)> {
    let offset = month.weekday().to_monday_zero_offset();
    let first = month.saturating_sub(i64::from(offset).days());
    let places = (0..WEEKS)
        .flat_map(move |row| (0..DAYS_PER_WEEK).map(move |column| cell(area, column, row)));
    first.series(1.day()).zip(places)
}

fn cell(area: Rect, column: u8, row: u8) -> Rect {
    Rect::new(
        area.x + f32::from(column) * CELL,
        area.y + HEADER + WEEKDAYS + f32::from(row) * CELL,
        CELL,
        CELL,
    )
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn days_start_on_the_monday_before_the_month() {
        let shown: Vec<Date> = days_of(date(2026, 12, 1), Rect::default())
            .map(|(day, _)| day)
            .collect();
        assert_eq!(shown.len(), 42);
        assert_eq!(shown[0], date(2026, 11, 30));
        assert_eq!(shown[41], date(2027, 1, 10));
    }
}
