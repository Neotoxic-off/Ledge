//! A pill that shows how busy a part of the PC is. Each part has its own kind of graph.

use ledge_win::{
    Result,
    canvas::{Align, Color, Rect, TextStyle},
};

use super::{content::PillAction, layout::BAR_HEIGHT, live::Percent};
use crate::features::PanelKind;
use crate::ui::{Slot, TextRole, Theme, Ui};

/// How many readings a trace shows.
pub const HISTORY: usize = 24;
const INSET: f32 = 4.0;
const RING: Rect = Rect::new(9.0, 9.0, 26.0, 26.0);
const RING_WIDTH: f32 = 3.5;
/// A small sign fits inside the ring.
const RING_SIGN: f32 = 10.0;
const SIGN: Rect = Rect::new(12.0, 0.0, 18.0, BAR_HEIGHT);
const SIGN_SIZE: f32 = 16.0;
const VALUE_WIDTH: f32 = 34.0;
const RING_VALUE: f32 = 42.0;
const TRACE_VALUE: f32 = 36.0;
/// Fits "999 GB free".
const ROOM_WIDTH: f32 = 80.0;
const DETAIL: Rect = Rect::new(RING_VALUE + VALUE_WIDTH, 0.0, 50.0, BAR_HEIGHT);
const TRACE: Rect = Rect::new(TRACE_VALUE + VALUE_WIDTH + 4.0, 13.0, 60.0, 18.0);
const TRACE_WIDTH: f32 = 1.6;
const TRACE_GROUND: f32 = 0.35;
const RIGHT: f32 = 14.0;
/// From here the PC is busy, then full.
const BUSY: u8 = 80;
const FULL: u8 = 95;

/// Two equal meters look the same, so nothing is redrawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meter {
    /// What a click opens.
    pub panel: PanelKind,
    /// What screen readers and the name bubble say.
    pub name: &'static str,
    pub sign: char,
    pub load: Percent,
    pub form: Form,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A ring that fills, for what is used up, with the amount in words.
    Ring(String),
    /// The same ring, with what is left in words in place of the percent.
    Room(String),
    /// The last readings, the latest on the right, for what changes all the time.
    Trace(Vec<Percent>),
}

impl Meter {
    pub fn width(&self) -> f32 {
        let end = match self.form {
            Form::Ring(_) => DETAIL.right(),
            Form::Room(_) => RING_VALUE + ROOM_WIDTH,
            Form::Trace(_) => TRACE.right(),
        };
        end + RIGHT
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>) -> Result<()> {
        let value = match &self.form {
            Form::Room(left) => left.clone(),
            Form::Ring(_) | Form::Trace(_) => format!("{}%", self.load.get()),
        };
        ui.region(Slot {
            area: Rect::new(0.0, 0.0, self.width(), BAR_HEIGHT).inset(INSET),
            name: &format!("{}: {value}", self.name),
            action: PillAction::TogglePanel(self.panel),
        });
        let (left, width) = match &self.form {
            Form::Ring(detail) => {
                self.draw_ring(ui)?;
                let quiet = TextRole::Label.style(ui.theme.muted, Align::Left);
                ui.canvas.text(detail, DETAIL, &quiet)?;
                (RING_VALUE, VALUE_WIDTH)
            }
            Form::Room(_) => {
                self.draw_ring(ui)?;
                (RING_VALUE, ROOM_WIDTH)
            }
            Form::Trace(history) => {
                self.draw_trace(ui, history)?;
                (TRACE_VALUE, VALUE_WIDTH)
            }
        };
        let words = Rect::new(left, 0.0, width, BAR_HEIGHT);
        let strong = TextRole::Strong.style(ui.theme.text, Align::Left);
        ui.canvas.text(&value, words, &strong)
    }

    fn draw_ring(&self, ui: &Ui<'_, '_, PillAction>) -> Result<()> {
        let (canvas, theme) = (ui.canvas, ui.theme);
        canvas.arc(RING, 1.0, RING_WIDTH, theme.track)?;
        let color = color_of(self.load, theme);
        canvas.arc(RING, self.load.part(), RING_WIDTH, color)?;
        self.draw_sign(ui, RING, RING_SIGN)
    }

    fn draw_trace(&self, ui: &Ui<'_, '_, PillAction>, history: &[Percent]) -> Result<()> {
        draw_history(ui, history, TRACE)?;
        self.draw_sign(ui, SIGN, SIGN_SIZE)
    }

    fn draw_sign(&self, ui: &Ui<'_, '_, PillAction>, area: Rect, size: f32) -> Result<()> {
        let style = TextStyle {
            size,
            ..TextRole::Icon.style(ui.theme.text, Align::Center)
        };
        let mut text = [0; 4];
        ui.canvas
            .text(self.sign.encode_utf8(&mut text), area, &style)
    }
}

/// The last readings as a line, coloured after the latest one.
pub fn draw_history<A>(ui: &Ui<'_, '_, A>, history: &[Percent], area: Rect) -> Result<()> {
    let latest = history.last().copied().unwrap_or(Percent::of(0.0));
    draw_curve(ui, history, area, color_of(latest, ui.theme))
}

/// The last readings of what is never too much.
pub fn draw_curve<A>(
    ui: &Ui<'_, '_, A>,
    history: &[Percent],
    area: Rect,
    color: Color,
) -> Result<()> {
    let points = points_of(history, area);
    let ground = color.with_alpha(TRACE_GROUND);
    ui.canvas.fill_under(&points, area, ground)?;
    ui.canvas.trace(&points, TRACE_WIDTH, color)
}

/// Where each reading stands. The latest one is at the right, and a short history leaves room for
/// what is not known at the left.
fn points_of(history: &[Percent], area: Rect) -> Vec<(f32, f32)> {
    let last = u16::try_from(HISTORY - 1).unwrap_or(1);
    let step = area.width / f32::from(last);
    let rights = std::iter::successors(Some(area.right()), |right| Some(right - step));
    let mut points: Vec<_> = rights
        .zip(history.iter().rev())
        .map(|(x, load)| (x, area.height.mul_add(-load.part(), area.bottom())))
        .collect();
    points.reverse();
    points
}

pub fn color_of(load: Percent, theme: Theme) -> Color {
    match load.get() {
        FULL.. => theme.danger,
        BUSY..FULL => theme.warn,
        _ => theme.accent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trace_ends_at_the_right_and_goes_up_with_the_load() {
        let area = Rect::new(20.0, 100.0, 230.0, 60.0);
        let known = [0.0, 0.5, 1.0].map(Percent::of);
        let points = [(230.0, 160.0), (240.0, 130.0), (250.0, 100.0)];
        assert_eq!(points_of(&known, area), points);
        assert_eq!(points_of(&[], area), []);
    }
}
