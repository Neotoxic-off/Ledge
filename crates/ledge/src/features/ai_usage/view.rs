//! The AI usage panel: numbers of the day and of the week.

use std::rc::Rc;

use ledge_core::ai_usage::Usage;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{AiUsage, worker::Report};
use crate::{
    bar::Percent,
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const SIZE: PanelSize = PanelSize {
    width: 400.0,
    height: 408.0,
};
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const GAP: f32 = 8.0;
const CARD: f32 = 88.0;
const INSET: f32 = 12.0;
const RING: f32 = 44.0;
const RING_WIDTH: f32 = 6.0;
const LINE: f32 = 20.0;
const FIGURE: f32 = 24.0;
const BUTTON: f32 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiUsageAction {
    ReadAgain,
}

pub struct AiUsageView {
    usage: Rc<AiUsage>,
    revision: u32,
}

impl AiUsageView {
    pub fn new(usage: Rc<AiUsage>) -> Self {
        usage.read();
        Self {
            revision: usage.revision.get(),
            usage,
        }
    }
}

impl View for AiUsageView {
    type Action = AiUsageAction;

    fn name(&self) -> &'static str {
        "Ledge AI usage"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, AiUsageAction>) -> Result<()> {
        let mut rows = Rows::new(SIZE.area().inset(PADDING), 0.0);
        ui.text("Claude Code", rows.row(TITLE), TextRole::BodyStrong)?;
        let table = rows.row(2.0 * (CARD + GAP) + 3.0 * (LINE + GAP));
        match self.usage.reading() {
            Some(Some(report)) => draw_report(ui, table, &report)?,
            Some(None) => ui.paragraph("Claude Code left no usage on this PC.", table)?,
            None => ui.paragraph("Reading the files of the week.", table)?,
        }
        ui.button(Slot {
            area: Rect::new(
                PADDING,
                SIZE.height - PADDING - BUTTON,
                SIZE.width - 2.0 * PADDING,
                BUTTON,
            ),
            name: "Read again",
            action: AiUsageAction::ReadAgain,
        })
    }

    fn act(&mut self, action: AiUsageAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (AiUsageAction::ReadAgain, Gesture::Click) => self.usage.read(),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn refresh(&mut self) -> bool {
        let has_changed = self.revision != self.usage.revision.get();
        self.revision = self.usage.revision.get();
        has_changed
    }
}

/// One card for each kind of token, then a line for the rest.
fn draw_report(ui: &Ui<'_, '_, AiUsageAction>, area: Rect, report: &Report) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    for pair in CARDS.chunks(2) {
        let row = rows.row(CARD);
        let width = (row.width - GAP) / 2.0;
        for (card, left) in pair.iter().zip([row.x, row.right() - width]) {
            draw_card(ui, Rect::new(left, row.y, width, row.height), *card, report)?;
        }
    }
    let words = |usage: &Usage| format!("{} sessions, {} projects", usage.sessions, usage.projects);
    let today = format!("Today: {}", words(&report.today));
    ui.text(&today, rows.row(LINE), TextRole::Label)?;
    let week = format!("7 days: {}", words(&report.week));
    ui.note(&week, rows.row(LINE), Align::Left)?;
    let note = "Numbers from files on this PC. Nothing is sent.";
    ui.note(note, rows.row(LINE), Align::Left)
}

/// The ring is the part of the week that was used today.
fn draw_card(
    ui: &Ui<'_, '_, AiUsageAction>,
    area: Rect,
    (name, value): (&str, Value),
    report: &Report,
) -> Result<()> {
    let (today, week) = (value(&report.today), value(&report.week));
    ui.card(area, ui.theme.control_radius);
    let top = area.y + (area.height - RING) / 2.0;
    let ring = Rect::new(area.x + INSET, top, RING, RING);
    ui.canvas.arc(ring, 1.0, RING_WIDTH, ui.theme.track)?;
    let part = Percent::of_total(today, week).part();
    ui.canvas.arc(ring, part, RING_WIDTH, ui.theme.accent)?;
    let left = ring.right() + INSET;
    let mut lines = Rows::new(
        Rect::new(left, area.y + INSET, area.right() - left, area.height),
        0.0,
    );
    ui.note(name, lines.row(LINE), Align::Left)?;
    ui.text(&short(today), lines.row(FIGURE), TextRole::Heading)?;
    let whole = format!("7 days: {}", short(week));
    ui.note(&whole, lines.row(LINE), Align::Left)
}

type Value = fn(&Usage) -> u64;

const CARDS: [(&str, Value); 4] = [
    ("Input", |usage| usage.tokens.input),
    ("Output", |usage| usage.tokens.output),
    ("Read from cache", |usage| usage.tokens.cache_read),
    ("Written to cache", |usage| usage.tokens.cache_written),
];

/// `1.2 M`: a card has no room for every digit.
fn short(value: u64) -> String {
    let unit = [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "k")]
        .into_iter()
        .find(|(size, _)| value >= *size);
    unit.map_or_else(
        || value.to_string(),
        |(size, name)| {
            let tenths = value / (size / 10);
            format!("{}.{} {name}", tenths / 10, tenths % 10)
        },
    )
}

#[cfg(test)]
mod tests {
    use ledge_core::ai_usage::Tokens;

    use super::*;
    use crate::pictures::{Outcome, quiet_ui, save, theme};

    #[test]
    fn large_numbers_are_short() {
        let shown = [0, 999, 1000, 1_260_000, 3_400_000_000].map(short);
        assert_eq!(shown, ["0", "999", "1.0 k", "1.2 M", "3.4 B"]);
    }

    #[test]
    #[ignore = "writes pictures to look at"]
    fn picture_of_the_usage() -> Outcome {
        let usage = |part: u64| Usage {
            tokens: Tokens {
                input: 48_200 * part,
                output: 310_000 * part,
                cache_read: 91_400_000 * part,
                cache_written: 2_700_000 * part,
            },
            sessions: 3,
            projects: 2,
        };
        let report = Report {
            today: usage(1),
            week: usage(4),
        };
        let area = Rect::new(0.0, 0.0, 360.0, 280.0);
        save("panel-usage", (area.width, area.height), |canvas| {
            theme().draw_ground(canvas, area, theme().body_radius)?;
            draw_report(&quiet_ui(canvas, theme()), area.inset(12.0), &report)
        })
    }
}
