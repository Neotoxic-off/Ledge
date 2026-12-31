//! The top of the panel of the day: a greeting, the time, and the week around today.

use jiff::{
    ToSpan,
    civil::{Date, DateTime},
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::view::DayAction;
use crate::{
    bar::greeting_at,
    features::PanelKind,
    hour::hour,
    ui::{Slot, TextRole, Ui},
};

pub const HEAD: f32 = 44.0;
pub const WEEK: f32 = 68.0;
const WEEK_RADIUS: f32 = 14.0;
const GREETING: f32 = 16.0;
const DATE: f32 = 24.0;
const TIME: f32 = 170.0;
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAY_NAME: f32 = 14.0;
const DAY_TOP: f32 = 8.0;
const DAY_CIRCLE: f32 = 28.0;
const MARK: f32 = 4.0;
const MARK_BOTTOM: f32 = 5.0;

pub fn draw_head(ui: &Ui<'_, '_, DayAction>, area: Rect, now: DateTime) -> Result<()> {
    let words = area.width - TIME;
    let greeting = Rect::new(area.x, area.y, words, GREETING);
    ui.note(greeting_at(now.time()), greeting, Align::Left)?;
    let date = Rect::new(area.x, area.bottom() - DATE, words, DATE);
    let day = now.strftime("%A %-d %B").to_string();
    ui.text(&day, date, TextRole::BodyStrong)?;
    let time = Rect::new(area.right() - TIME, area.y, TIME, area.height);
    let figure = TextRole::Figure.style(ui.theme.text, Align::Right);
    ui.canvas.text(&hour(now.time()), time, &figure)
}

/// The days from Monday to Sunday. `is_marked` tells which ones hold something.
pub fn draw_week(
    ui: &mut Ui<'_, '_, DayAction>,
    area: Rect,
    today: Date,
    is_marked: impl Fn(Date) -> bool,
) -> Result<()> {
    ui.card(area, WEEK_RADIUS);
    ui.region(Slot {
        area,
        name: "Open the calendar",
        action: DayAction::Open(PanelKind::Calendar),
    });
    let width = area.width / 7.0;
    let mut left = area.x;
    for (name, day) in DAYS.iter().zip(week_of(today)) {
        let cell = Rect::new(left, area.y, width, area.height);
        draw_day(ui, cell, (name, day), day == today)?;
        if is_marked(day) {
            let mark = Rect::new(
                cell.x + (cell.width - MARK) / 2.0,
                cell.bottom() - MARK_BOTTOM - MARK,
                MARK,
                MARK,
            );
            ui.canvas.fill(mark, MARK / 2.0, ui.theme.accent);
        }
        left += width;
    }
    Ok(())
}

fn draw_day(
    ui: &Ui<'_, '_, DayAction>,
    cell: Rect,
    (name, day): (&str, Date),
    is_today: bool,
) -> Result<()> {
    let word = Rect::new(cell.x, cell.y + DAY_TOP, cell.width, DAY_NAME);
    ui.note(name, word, Align::Center)?;
    let left = cell.x + (cell.width - DAY_CIRCLE) / 2.0;
    let circle = Rect::new(left, word.bottom() + 2.0, DAY_CIRCLE, DAY_CIRCLE);
    let color = if is_today {
        ui.canvas.fill(circle, DAY_CIRCLE / 2.0, ui.theme.accent);
        ui.theme.on_accent
    } else {
        ui.theme.text
    };
    let style = TextRole::Strong.style(color, Align::Center);
    ui.canvas.text(&day.day().to_string(), circle, &style)
}

/// Nothing past the last day that a date can tell.
fn week_of(day: Date) -> impl Iterator<Item = Date> {
    let back = i64::from(day.weekday().to_monday_zero_offset());
    (0..7_i64).filter_map(move |place| day.checked_add((place - back).days()).ok())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_week_goes_from_monday_to_sunday_over_the_end_of_a_year() {
        for day in [date(2026, 12, 28), date(2027, 1, 1), date(2027, 1, 3)] {
            let week: Vec<Date> = week_of(day).collect();
            assert_eq!(week.len(), 7);
            assert_eq!((week[0], week[6]), (date(2026, 12, 28), date(2027, 1, 3)));
        }
    }
}
