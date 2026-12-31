//! One floating pill of the bar.

use jiff::civil::DateTime;
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Flow, Font, Rect, TextStyle, Weight},
    monitors::Monitor,
    surface::{Bounds, Compositor, Input, Surface, SurfaceId},
};

use super::layout::BAR_HEIGHT;
use crate::ui::{Theme, draw_hover};

const PADDING: f32 = 16.0;
const TEXT_GAP: f32 = 8.0;
const START_WIDTH: f32 = 48.0;
const TEXT_SIZE: f32 = 13.0;
const HOVER_INSET: f32 = 4.0;
const BORDER_WIDTH: f32 = 1.0;
/// The launcher sign: two unequal blocks standing on a line.
const LAUNCHER: [Rect; 3] = [
    Rect::new(3.0, 3.0, 4.0, 9.0),
    Rect::new(9.0, 7.0, 4.0, 5.0),
    Rect::new(3.0, 13.5, 10.0, 1.5),
];
const LAUNCHER_SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    Start,
    Clock,
}

impl PillKind {
    const fn name(self) -> &'static str {
        match self {
            Self::Start => "Ledge start",
            Self::Clock => "Ledge clock",
        }
    }
}

/// What a pill shows. Two equal contents look the same, so nothing is redrawn.
#[derive(Debug, Clone, PartialEq)]
enum Content {
    Start,
    Clock { time: String, date: String },
}

pub struct Pill {
    kind: PillKind,
    surface: Surface,
    content: Option<Content>,
    theme: Option<Theme>,
    is_hovered: bool,
    width: f32,
    is_stale: bool,
}

impl Pill {
    pub fn open(compositor: &Compositor, kind: PillKind, monitor: &Monitor) -> Result<Self> {
        let hidden = Bounds {
            width: 1,
            height: 1,
            ..monitor.bounds
        };
        Ok(Self {
            kind,
            surface: compositor.surface(kind.name(), hidden, monitor.scale)?,
            content: None,
            theme: None,
            is_hovered: false,
            width: 0.0,
            is_stale: true,
        })
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    /// Takes the latest state and returns the width the pill needs.
    pub fn update(&mut self, now: DateTime, theme: Theme) -> Result<f32> {
        let content = match self.kind {
            PillKind::Start => Content::Start,
            PillKind::Clock => clock(now),
        };
        if self.content.as_ref() != Some(&content) || self.theme != Some(theme) {
            self.width = self.measure(&content, theme)?;
            self.content = Some(content);
            self.theme = Some(theme);
            self.is_stale = true;
        }
        Ok(self.width)
    }

    /// Moves the pill, redraws it when needed and makes it visible.
    pub fn show_at(&mut self, place: Bounds, scale: f32) -> Result<()> {
        if self.surface.bounds() != place {
            self.surface.place(place, scale)?;
            self.is_stale = true;
        }
        if self.is_stale {
            self.draw()?;
            self.surface.set_visible(true);
            self.is_stale = false;
        }
        Ok(())
    }

    pub fn handle(&mut self, input: Input) {
        let is_hovered = match input {
            Input::Move { .. } => true,
            Input::Leave => false,
            _ => return,
        };
        self.is_stale |= is_hovered != self.is_hovered;
        self.is_hovered = is_hovered;
    }

    fn measure(&self, content: &Content, theme: Theme) -> Result<f32> {
        let Content::Clock { time, date } = content else {
            return Ok(START_WIDTH);
        };
        let time = self
            .surface
            .measure(time, &time_style(theme), f32::MAX)?
            .width;
        let date = self
            .surface
            .measure(date, &date_style(theme), f32::MAX)?
            .width;
        Ok(2.0 * PADDING + time + TEXT_GAP + date)
    }

    fn draw(&mut self) -> Result<()> {
        let (Some(content), Some(theme)) = (&self.content, self.theme) else {
            return Ok(());
        };
        let area = Rect::new(0.0, 0.0, self.width, BAR_HEIGHT);
        let is_hovered = self.is_hovered;
        self.surface.draw(|canvas| {
            let radius = BAR_HEIGHT / 2.0;
            canvas.fill(area, radius, theme.background);
            canvas.stroke(area, radius, BORDER_WIDTH, theme.border);
            if is_hovered {
                draw_hover(canvas, theme, area.inset(HOVER_INSET), radius);
            }
            match content {
                Content::Start => draw_launcher(canvas, theme, area),
                Content::Clock { time, date } => draw_clock(canvas, theme, area, (time, date))?,
            }
            Ok(())
        })
    }
}

fn clock(now: DateTime) -> Content {
    Content::Clock {
        time: now.strftime("%H:%M").to_string(),
        date: now.strftime("%a %-d").to_string(),
    }
}

fn draw_launcher(canvas: &Canvas, theme: Theme, area: Rect) {
    let left = area.x + (area.width - LAUNCHER_SIZE) / 2.0;
    let top = area.y + (area.height - LAUNCHER_SIZE) / 2.0;
    for block in LAUNCHER {
        let place = Rect::new(left + block.x, top + block.y, block.width, block.height);
        canvas.fill(place, 0.0, theme.text);
    }
}

fn draw_clock(canvas: &Canvas, theme: Theme, area: Rect, texts: (&str, &str)) -> Result<()> {
    let (time, date) = texts;
    let line = Rect::new(
        PADDING,
        0.0,
        (area.width - 2.0 * PADDING).max(0.0),
        area.height,
    );
    canvas.text(time, line, &time_style(theme))?;
    let date_style = TextStyle {
        align: Align::Right,
        ..date_style(theme)
    };
    canvas.text(date, line, &date_style)
}

const fn time_style(theme: Theme) -> TextStyle {
    TextStyle {
        font: Font::Text,
        size: TEXT_SIZE,
        weight: Weight::Semibold,
        align: Align::Left,
        color: theme.text,
        flow: Flow::Line,
    }
}

const fn date_style(theme: Theme) -> TextStyle {
    TextStyle {
        weight: Weight::Regular,
        color: theme.muted,
        ..time_style(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_shows_hours_minutes_and_day() {
        let now = jiff::civil::date(2026, 12, 31).at(9, 5, 0, 0);
        let expected = Content::Clock {
            time: "09:05".to_owned(),
            date: "Thu 31".to_owned(),
        };
        assert_eq!(clock(now), expected);
    }
}
