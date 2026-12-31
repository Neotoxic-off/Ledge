//! Several lines of text that the user can edit, with headings and checkboxes.

use std::ops::Range;

use ledge_core::notes::{Check, HeadingLevel, Line, LineNumber, parse_lines};
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Flow, Rect, TextMap, TextStyle},
};

use super::{PADDING, Ui};
use crate::ui::{
    Control, Role, Scroll, Slot, TextField, TextRole, Theme, draw_icon,
    text_field::{Reach, Target},
};

const LINE_GAP: f32 = 4.0;
const CHECK_COLUMN: f32 = 32.0;
const CHECK_SIZE: f32 = 16.0;
const CHECK_RADIUS: f32 = 3.0;
const CHECK_STROKE: f32 = 1.5;
const CHECK_ICON: char = '\u{E73E}';
/// The page grows with its text.
const PAGE_HEIGHT: f32 = 1.0e6;

/// How a line of a note is shown.
struct LineLook {
    role: TextRole,
    color: Color,
    check: Option<Check>,
    /// Bytes of the marks at the start, hidden while the caret is on another line.
    hidden: usize,
}

struct LaidLine<'text> {
    map: TextMap<'text>,
    /// The whole line in the text, without its line break.
    range: Range<usize>,
    look: LineLook,
    area: Rect,
}

/// The lines laid out under each other, from the origin.
struct Page<'text> {
    lines: Vec<LaidLine<'text>>,
    height: f32,
}

impl LineLook {
    fn of(line: &str, theme: Theme) -> Self {
        let plain = Self {
            role: TextRole::Body,
            color: theme.text,
            check: None,
            hidden: 0,
        };
        match parse_lines(line).next() {
            Some(Line::Heading { level, .. }) => Self {
                role: match level {
                    HeadingLevel::One => TextRole::Title,
                    HeadingLevel::Two => TextRole::Heading,
                    HeadingLevel::Three => TextRole::BodyStrong,
                },
                hidden: line.find(' ').map_or(0, |space| space + 1),
                ..plain
            },
            Some(Line::Checkbox { check, .. }) => Self {
                check: Some(check),
                color: match check {
                    Check::Open => theme.text,
                    Check::Done => theme.muted,
                },
                hidden: line.find("] ").map_or(line.len(), |mark| mark + 2),
                ..plain
            },
            Some(Line::Text(_)) | None => plain,
        }
    }
}

impl LaidLine<'_> {
    /// Where the visible text starts in the whole text.
    const fn start(&self) -> usize {
        self.range.start + self.look.hidden
    }

    fn caret(&self, position: usize) -> Result<Rect> {
        self.map.caret(position.saturating_sub(self.start()))
    }

    fn position_at(&self, x: f32, y: f32) -> Result<usize> {
        Ok(self.start() + self.map.position_at(x, y)?)
    }

    fn selection(&self, selection: &Range<usize>) -> Result<Vec<Rect>> {
        let first = selection.start.max(self.start()) - self.start();
        let last = selection.end.min(self.range.end).max(self.start()) - self.start();
        self.map.selection(first..last.max(first))
    }
}

impl<'text> Page<'text> {
    // shortcut: every line is laid out at each drawing, keep them when notes reach thousands of
    // lines.
    fn lay_out(
        canvas: &Canvas<'_>,
        theme: Theme,
        text: &'text str,
        caret: usize,
        width: f32,
    ) -> Result<Self> {
        let mut page = Self {
            lines: Vec::new(),
            height: 0.0,
        };
        let mut start = 0;
        for line in text.split('\n') {
            let range = start..start + line.len();
            let mut look = LineLook::of(line, theme);
            if (range.start..=range.end).contains(&caret) {
                look.hidden = 0;
            }
            let left = look.check.map_or(0.0, |_| CHECK_COLUMN);
            let limit = Rect::new(left, page.height, (width - left).max(0.0), PAGE_HEIGHT);
            let style = TextStyle {
                flow: Flow::Paragraph,
                ..look.role.style(look.color, Align::Left)
            };
            let map = canvas.text_map(&line[look.hidden..], limit, &style)?;
            let area = Rect::new(0.0, page.height, width, map.height()?);
            page.height = area.bottom() + LINE_GAP;
            start = range.end + 1;
            page.lines.push(LaidLine {
                map,
                range,
                look,
                area,
            });
        }
        Ok(page)
    }

    fn position_at(&self, x: f32, y: f32) -> Result<usize> {
        let below = self.lines.partition_point(|line| line.area.y <= y);
        match self.lines.get(below.saturating_sub(1)) {
            Some(line) => line.position_at(x, y),
            None => Ok(0),
        }
    }

    fn caret(&self, position: usize) -> Result<Rect> {
        let below = self
            .lines
            .partition_point(|line| line.range.start <= position);
        match self.lines.get(below.saturating_sub(1)) {
            Some(line) => line.caret(position),
            None => Ok(Rect::default()),
        }
    }

    /// Moves the caret to a place that the user pointed at, or some lines away.
    fn put_caret(
        &self,
        field: &mut TextField,
        (target, reach): (Target, Reach),
        scrolled: f32,
    ) -> Result<()> {
        match target {
            Target::Point(point) => {
                let position = self.position_at(point.x - PADDING, point.y - PADDING + scrolled)?;
                field.put_caret(position, reach);
            }
            Target::Lines(count) => {
                let caret = self.caret(field.caret())?;
                let x = field.keep_column(caret.x);
                let y = caret.y + caret.height / 2.0 + count * (caret.height + LINE_GAP);
                let position = if y < 0.0 {
                    0
                } else if y > self.height {
                    field.text().len()
                } else {
                    self.position_at(x, y)?
                };
                field.put_caret_in_column(position, reach);
            }
        }
        Ok(())
    }
}

impl<A> Ui<'_, '_, A> {
    /// Lines of text the user can edit. `toggle` is the action of the checkbox of a line.
    pub fn editor(
        &mut self,
        slot: Slot<'_, A>,
        field: &mut TextField,
        scroll: &mut Scroll,
        toggle: impl Fn(LineNumber) -> A,
    ) -> Result<()> {
        let inner = slot.area.inset(PADDING);
        let text = field.text().to_owned();
        let lay_out = |caret| Page::lay_out(self.canvas, self.theme, &text, caret, inner.width);
        let mut page = lay_out(field.caret())?;
        for target in field.take_targets() {
            page.put_caret(field, target, scroll.offset())?;
            // The line of the caret shows its marks: its width may have changed.
            page = lay_out(field.caret())?;
        }
        scroll.fit(inner.height, page.height);
        if field.take_moved() {
            let caret = page.caret(field.caret())?;
            scroll.reveal(caret.y, caret.height);
        }
        let has_focus = self.next_has_focus();
        // Recorded without a highlight: a page that lights up under the pointer is hard to read.
        self.controls.push(Control {
            area: slot.area,
            name: slot.name.to_owned(),
            role: Role::TextField,
            text: None,
            action: slot.action,
        });
        self.tell(|| field.spoken());
        self.scrolled(inner, page.height, scroll, |ui, content| {
            ui.draw_page(page, content, has_focus.then_some(&*field), toggle)
        })
    }

    fn draw_page(
        &mut self,
        page: Page<'_>,
        content: Rect,
        focused: Option<&TextField>,
        toggle: impl Fn(LineNumber) -> A,
    ) -> Result<()> {
        let caret_line = focused.map(|field| {
            page.lines
                .partition_point(|line| line.range.start <= field.caret())
                .saturating_sub(1)
        });
        for (number, mut line) in page.lines.into_iter().enumerate() {
            let place = Rect::new(
                content.x,
                content.y + line.area.y,
                line.area.width,
                line.area.height,
            );
            let left = line.look.check.map_or(0.0, |_| CHECK_COLUMN);
            line.map.move_to(place.x + left, place.y);
            if let Some(field) = focused {
                self.draw_selection(&line.selection(&field.selection())?);
                if caret_line == Some(number) {
                    self.draw_caret(line.caret(field.caret())?);
                }
            }
            self.canvas.draw_map(&line.map, line.look.color);
            if let Some(check) = line.look.check {
                let area = Rect::new(place.x, place.y, CHECK_COLUMN, place.height);
                self.check_box(area, check, toggle(LineNumber(number)))?;
            }
        }
        Ok(())
    }

    /// A box that is ticked or not, for something to do.
    pub fn check_box(&mut self, area: Rect, check: Check, action: A) -> Result<()> {
        let place = Rect::new(
            area.x + (area.width - CHECK_SIZE) / 2.0,
            area.y + (area.height - CHECK_SIZE) / 2.0,
            CHECK_SIZE,
            CHECK_SIZE,
        );
        let (theme, is_on) = (self.theme, check == Check::Done);
        if is_on {
            self.canvas.fill(place, CHECK_RADIUS, theme.accent);
            draw_icon(self.canvas, CHECK_ICON, place, theme.on_accent)?;
        } else {
            self.canvas
                .stroke(place, CHECK_RADIUS, CHECK_STROKE, theme.edge);
        }
        let name = if is_on { "Done" } else { "To do" };
        self.record(Slot { area, name, action }, Role::Toggle { is_on });
        Ok(())
    }
}
