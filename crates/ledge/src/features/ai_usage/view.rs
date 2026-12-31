//! The AI usage panel: numbers of the day and of the week.

use std::rc::Rc;

use ledge_core::ai_usage::Usage;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{AiUsage, worker::Report};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const SIZE: PanelSize = PanelSize {
    width: 400.0,
    height: 372.0,
};
const PADDING: f32 = 20.0;
const TITLE: f32 = 36.0;
const ROW: f32 = 32.0;
const BUTTON: f32 = 44.0;
const COLUMN: f32 = 120.0;
const DIGITS_IN_GROUP: usize = 3;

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
        ui.text("Claude Code", rows.row(TITLE), TextRole::Title)?;
        let table = rows.row(8.0 * ROW);
        match self.usage.reading() {
            Some(Some(report)) => draw_table(ui, table, &report)?,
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

fn draw_table(ui: &Ui<'_, '_, AiUsageAction>, area: Rect, report: &Report) -> Result<()> {
    let mut rows = Rows::new(area, 0.0);
    let head = rows.row(ROW);
    draw_cells(ui, head, ["", "Today", "7 days"], TextRole::Caption)?;
    for (name, value) in LINES {
        let (today, week) = (grouped(value(&report.today)), grouped(value(&report.week)));
        let cells = [name, today.as_str(), week.as_str()];
        draw_cells(ui, rows.row(ROW), cells, TextRole::Label)?;
    }
    let note = "Numbers from files on this PC. Nothing is sent.";
    ui.note(note, rows.row(ROW), Align::Left)
}

type Value = fn(&Usage) -> u64;

const LINES: [(&str, Value); 6] = [
    ("Input tokens", |usage| usage.tokens.input),
    ("Output tokens", |usage| usage.tokens.output),
    ("Read from cache", |usage| usage.tokens.cache_read),
    ("Written to cache", |usage| usage.tokens.cache_written),
    ("Sessions", |usage| count(usage.sessions)),
    ("Projects", |usage| count(usage.projects)),
];

fn count(items: usize) -> u64 {
    u64::try_from(items).unwrap_or(u64::MAX)
}

fn draw_cells(
    ui: &Ui<'_, '_, AiUsageAction>,
    row: Rect,
    [name, today, week]: [&str; 3],
    role: TextRole,
) -> Result<()> {
    let first = Rect::new(row.x, row.y, row.width - 2.0 * COLUMN, row.height);
    ui.text(name, first, role)?;
    let style = role.style(ui.theme.text, Align::Right);
    let second = Rect::new(first.right(), row.y, COLUMN, row.height);
    ui.canvas.text(today, second, &style)?;
    let third = Rect::new(second.right(), row.y, COLUMN, row.height);
    ui.canvas.text(week, third, &style)
}

/// `1 234 567`.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / DIGITS_IN_GROUP);
    for (index, digit) in digits.chars().enumerate() {
        let left = digits.len() - index;
        if index > 0 && left.is_multiple_of(DIGITS_IN_GROUP) {
            text.push('\u{202F}');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_in_groups_of_three() {
        let shown = [0, 999, 1000, 1_234_567].map(|value| grouped(value).replace('\u{202F}', " "));
        assert_eq!(shown, ["0", "999", "1 000", "1 234 567"]);
    }
}
