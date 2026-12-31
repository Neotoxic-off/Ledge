//! A pill that shows how busy a part of the PC is.

use ledge_win::{
    Result,
    canvas::{Align, Color, Rect},
};

use super::{content::PillAction, layout::BAR_HEIGHT, live::Percent, status::StatusAction};
use crate::ui::{Slot, TextRole, Theme, Ui};

pub const WIDTH: f32 = 100.0;
const INSET: f32 = 4.0;
const LEFT: f32 = 16.0;
const CONTENT: f32 = WIDTH - 2.0 * LEFT;
const WORDS: Rect = Rect::new(LEFT, 11.0, CONTENT, 20.0);
const LINE: Rect = Rect::new(LEFT, 36.0, CONTENT, 4.0);
/// From here the PC is busy, then full.
const BUSY: u8 = 80;
const FULL: u8 = 95;

/// Two equal meters look the same, so nothing is redrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meter {
    /// What screen readers and the name bubble say.
    pub name: &'static str,
    pub caption: &'static str,
    pub load: Percent,
}

impl Meter {
    pub fn draw(self, ui: &mut Ui<'_, '_, PillAction>) -> Result<()> {
        let value = format!("{}%", self.load.get());
        ui.region(Slot {
            area: Rect::new(0.0, 0.0, WIDTH, BAR_HEIGHT).inset(INSET),
            name: &format!("{}: {value}", self.name),
            action: PillAction::Status(StatusAction::OpenTaskManager),
        });
        let theme = ui.theme;
        let radius = LINE.height / 2.0;
        ui.canvas.fill(LINE, radius, theme.track);
        // Never shorter than its round ends.
        let width = (LINE.width * self.load.part()).max(LINE.height);
        let level = Rect::new(LINE.x, LINE.y, width, LINE.height);
        ui.canvas.fill(level, radius, color_of(self.load, theme));
        let caption = TextRole::Caption.style(theme.muted, Align::Left);
        ui.canvas.text(self.caption, WORDS, &caption)?;
        let strong = TextRole::Strong.style(theme.text, Align::Right);
        ui.canvas.text(&value, WORDS, &strong)
    }
}

fn color_of(load: Percent, theme: Theme) -> Color {
    match load.get() {
        FULL.. => theme.danger,
        BUSY..FULL => theme.warn,
        _ => theme.accent,
    }
}
