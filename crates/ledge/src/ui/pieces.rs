//! Small drawings that several views share.

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Slot, TextRole, Ui};

const LINE: f32 = 20.0;
const BUTTON_GAP: f32 = 8.0;

impl<A> Ui<'_, '_, A> {
    /// How much is done, from 0 to 1. It cannot be changed, unlike a slider.
    pub fn progress(&self, track: Rect, value: f32) {
        let radius = track.height / 2.0;
        self.canvas.fill(track, radius, self.theme.track);
        let done = Rect::new(
            track.x,
            track.y,
            track.width * value.clamp(0.0, 1.0),
            track.height,
        );
        if done.width >= track.height {
            self.canvas.fill(done, radius, self.theme.accent);
        }
    }

    /// Buttons of the same width, side by side.
    pub fn buttons(&mut self, row: Rect, buttons: &[(&str, A)]) -> Result<()>
    where
        A: Copy,
    {
        let share: f32 = buttons.iter().map(|_| 1.0).sum();
        let width = (row.width + BUTTON_GAP) / share - BUTTON_GAP;
        let mut left = row.x;
        for &(name, action) in buttons {
            let area = Rect::new(left, row.y, width, row.height);
            self.button(Slot { area, name, action })?;
            left = area.right() + BUTTON_GAP;
        }
        Ok(())
    }

    /// A title with a line of detail below it, in the middle of an area.
    pub fn two_lines(&self, title: &str, detail: &str, area: Rect) -> Result<()> {
        let top = area.y + (area.height - 2.0 * LINE) / 2.0;
        let line = |y| Rect::new(area.x, y, area.width, LINE);
        self.text(title, line(top), TextRole::Strong)?;
        self.note(detail, line(top + LINE), Align::Left)
    }
}
