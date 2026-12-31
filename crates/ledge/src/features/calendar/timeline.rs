//! The hours of a day, with what happens at each time.

use jiff::civil::{Date, DateTime, Time, time};
use ledge_core::agenda::{Agenda, Item, ItemId};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    entry::{hours, kind_name},
    free::describe_gap,
    rows::draw_delete,
    view::CalendarAction,
};
use crate::{
    hour::hour,
    ui::{Slot, TextRole, Ui},
};

pub const HOUR: f32 = 48.0;
pub const DAY_HEIGHT: f32 = 24.0 * HOUR;
const LABEL: f32 = 64.0;
const BLOCK: f32 = 40.0;
const GAP: f32 = 4.0;
const EDGE: f32 = 3.0;
const BUTTON: f32 = 32.0;
const NOW_WIDTH: f32 = 2.0;
const MARK: f32 = 16.0;

struct Timed {
    id: ItemId,
    item: Item,
    time: Time,
}

/// The part of the day that a block covers, from midnight.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    top: f32,
    height: f32,
}

impl Span {
    /// Tall enough for two lines of text, and never below the end of the day.
    // shortcut: what lasts over midnight is drawn on its first day only, extend when nights matter.
    fn of(day: Date, timed: &Timed) -> Self {
        let top = top_of(timed.time);
        let end = timed.item.schedule.end_after(day.to_datetime(timed.time));
        let bottom = end.map_or(0.0, |end| {
            if end.date() == day {
                top_of(end.time())
            } else {
                DAY_HEIGHT
            }
        });
        Self {
            top,
            height: (bottom - top).max(BLOCK),
        }
    }

    fn bottom(self) -> f32 {
        self.top + self.height
    }
}

/// Distance of a time from midnight.
pub fn top_of(time: Time) -> f32 {
    (f32::from(time.hour()) + f32::from(time.minute()) / 60.0) * HOUR
}

pub fn draw_timeline(
    ui: &mut Ui<'_, '_, CalendarAction>,
    area: Rect,
    (agenda, day): (&Agenda, Date),
    now: DateTime,
) -> Result<()> {
    for number in 0..24_i8 {
        let y = area.y + f32::from(number) * HOUR;
        let label = Rect::new(area.x, y, LABEL - GAP, 16.0);
        ui.note(&hour(time(number, 0, 0, 0)), label, Align::Left)?;
        let line = Rect::new(area.x + LABEL, y, area.width - LABEL, 1.0);
        ui.canvas.fill(line, 0.0, ui.theme.border);
    }
    let blocks = timed_on(agenda, day);
    let spans: Vec<Span> = blocks.iter().map(|timed| Span::of(day, timed)).collect();
    draw_free(ui, area, &spans, (agenda, day, now))?;
    let (lanes, count) = lanes(&spans);
    let width = (area.width - LABEL) / f32::from(count);
    for ((timed, span), lane) in blocks.iter().zip(spans).zip(lanes) {
        let left = area.x + LABEL + f32::from(lane) * width;
        let block = Rect::new(left, area.y + span.top + 1.0, width - GAP, span.height);
        draw_block(ui, block, timed)?;
    }
    if day == now.date() {
        let y = area.y + top_of(now.time());
        let line = Rect::new(area.x + LABEL - GAP, y, area.width - LABEL + GAP, NOW_WIDTH);
        ui.canvas.fill(line, 0.0, ui.theme.accent);
    }
    Ok(())
}

/// Marks the gaps with a line along the hours and a few words, behind the blocks.
fn draw_free(
    ui: &Ui<'_, '_, CalendarAction>,
    area: Rect,
    spans: &[Span],
    (agenda, day, now): (&Agenda, Date, DateTime),
) -> Result<()> {
    for gap in agenda.free_on(day, now) {
        let (start, end) = (top_of(gap.start) + GAP, top_of(gap.end) - GAP);
        let line = Rect::new(area.x + LABEL - GAP, area.y + start, EDGE, end - start);
        ui.canvas.fill(line, 0.0, ui.theme.track);
        if let Some(top) = clear_spot(spans, start, end) {
            let left = area.x + LABEL + 2.0 * GAP;
            let mark = Rect::new(left, area.y + below_line(top), area.right() - left, MARK);
            ui.note(&describe_gap(gap, day, now), mark, Align::Left)?;
        }
    }
    Ok(())
}

/// Moves a mark that an hour line would cross to just below that line.
fn below_line(top: f32) -> f32 {
    let line = (top / HOUR).ceil() * HOUR;
    if line < top + MARK { line + 1.0 } else { top }
}

/// The first place for a mark between `start` and `end` that no block covers. `spans` is in order.
fn clear_spot(spans: &[Span], start: f32, end: f32) -> Option<f32> {
    let spot = spans.iter().fold(start, |spot, span| {
        let is_covered = span.top < spot + MARK && span.bottom() > spot;
        if is_covered {
            span.bottom() + GAP
        } else {
            spot
        }
    });
    (spot + MARK <= end).then_some(spot)
}

fn timed_on(agenda: &Agenda, day: Date) -> Vec<Timed> {
    let mut found: Vec<Timed> = agenda
        .on_day(day)
        .filter_map(|(id, item)| {
            Some(Timed {
                id,
                item: item.clone(),
                time: item.schedule.time?,
            })
        })
        .collect();
    found.sort_by_key(|timed| timed.time);
    found
}

/// Puts blocks that would overlap side by side. `spans` is in order. Returns the lane of each block,
/// and how many lanes there are.
fn lanes(spans: &[Span]) -> (Vec<u8>, u8) {
    let mut ends: Vec<f32> = Vec::new();
    let mut lanes = Vec::with_capacity(spans.len());
    for span in spans {
        let free = ends.iter().position(|end| *end <= span.top);
        let lane = free.unwrap_or_else(|| {
            ends.push(0.0);
            ends.len() - 1
        });
        ends[lane] = span.bottom();
        lanes.push(u8::try_from(lane).unwrap_or(u8::MAX));
    }
    (lanes, u8::try_from(ends.len().max(1)).unwrap_or(u8::MAX))
}

fn draw_block(ui: &mut Ui<'_, '_, CalendarAction>, block: Rect, timed: &Timed) -> Result<()> {
    ui.canvas.fill(block, EDGE, ui.theme.raised);
    let edge = Rect::new(block.x, block.y, EDGE, block.height);
    ui.canvas.fill(edge, 0.0, ui.theme.accent);
    let delete = Rect::new(block.right() - BUTTON, block.y, BUTTON, BLOCK);
    ui.region(Slot {
        area: Rect::new(block.x, block.y, delete.x - block.x, block.height),
        name: &format!("Change {}", timed.item.title),
        action: CalendarAction::Edit(timed.id),
    });
    let text = Rect::new(
        edge.right() + 2.0 * GAP,
        block.y + GAP / 2.0,
        delete.x - edge.right() - 3.0 * GAP,
        BLOCK / 2.0 - GAP / 2.0,
    );
    ui.text(&timed.item.title, text, TextRole::Strong)?;
    let below = Rect::new(text.x, text.bottom(), text.width, text.height);
    let hours = hours(&timed.item.schedule).unwrap_or_default();
    let kind = kind_name(&timed.item.kind, &timed.item.schedule);
    ui.note(&format!("{hours}, {kind}"), below, Align::Left)?;
    let remove = CalendarAction::Remove(timed.id);
    draw_delete(ui, delete, &timed.item.title, remove)
}

#[cfg(test)]
mod tests {
    use ledge_core::{agenda::Kind, schedule::Schedule};

    use super::*;

    fn blocks(tops: &[f32]) -> Vec<Span> {
        let block = |top: &f32| Span {
            top: *top,
            height: BLOCK,
        };
        tops.iter().map(block).collect()
    }

    #[test]
    fn blocks_that_overlap_get_their_own_lane() {
        assert_eq!(lanes(&[]), (vec![], 1));
        assert_eq!(lanes(&blocks(&[0.0, 48.0])), (vec![0, 0], 1));
        assert_eq!(lanes(&blocks(&[0.0, 10.0, 41.0])), (vec![0, 1, 0], 2));
    }

    #[test]
    fn a_mark_is_not_crossed_by_an_hour_line() {
        assert_eq!(below_line(40.0), 49.0);
        assert_eq!(below_line(50.0), 50.0);
    }

    #[test]
    fn a_mark_goes_below_the_blocks_that_cover_it() {
        let spot = |tops: &[f32], start, end| clear_spot(&blocks(tops), start, end);
        assert_eq!(spot(&[], 10.0, 26.0), Some(10.0));
        assert_eq!(spot(&[30.0, 60.0], 40.0, 200.0), Some(104.0));
        assert_eq!(spot(&[100.0], 10.0, 200.0), Some(10.0));
        assert_eq!(spot(&[0.0], 10.0, 50.0), None);
    }

    #[test]
    fn a_block_is_as_tall_as_what_it_shows() {
        const DAY: Date = Date::constant(2027, 1, 5);
        let span = |start: i8, end: Option<i8>| {
            let hour = |hour| Time::constant(hour, 0, 0, 0);
            let schedule = Schedule {
                end: end.map(hour),
                ..Schedule::once(DAY, Some(hour(start)))
            };
            let mut agenda = Agenda::default();
            agenda.add("entry".to_owned(), schedule, Kind::Event);
            timed_on(&agenda, DAY)
                .iter()
                .map(|timed| Span::of(DAY, timed).height)
                .collect::<Vec<_>>()
        };
        assert_eq!(span(10, None), [BLOCK]);
        assert_eq!(span(10, Some(13)), [3.0 * HOUR]);
        assert_eq!(span(22, Some(2)), [2.0 * HOUR]);
    }

    #[test]
    fn a_time_has_its_place_in_the_day() {
        assert_eq!(top_of(Time::constant(1, 30, 0, 0)), 72.0);
    }
}
