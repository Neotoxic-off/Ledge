//! The pill of the network: how fast the PC receives, above how fast it sends.

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{content::PillAction, layout::BAR_HEIGHT};
use crate::{
    features::PanelKind,
    ui::{Slot, TextRole, Ui},
};

/// Wide enough for every speed: the bar never moves when they change.
pub const WIDTH: f32 = 98.0;
const INSET: f32 = 4.0;
const LEFT: f32 = 16.0;
const LINE: f32 = 16.0;
const TOP: f32 = (BAR_HEIGHT - 2.0 * LINE) / 2.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrafficPill {
    pub download: String,
    pub upload: String,
}

impl TrafficPill {
    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>) -> Result<()> {
        ui.region(Slot {
            area: Rect::new(0.0, 0.0, WIDTH, BAR_HEIGHT).inset(INSET),
            name: &format!("Network: {} down, {} up", self.download, self.upload),
            action: PillAction::TogglePanel(PanelKind::Network),
        });
        let sign = TextRole::Caption.style(ui.theme.muted, Align::Left);
        let value = TextRole::Caption.style(ui.theme.text, Align::Right);
        let lines = [("↓", &self.download, TOP), ("↑", &self.upload, TOP + LINE)];
        for (arrow, speed, top) in lines {
            let line = Rect::new(LEFT, top, WIDTH - 2.0 * LEFT, LINE);
            ui.canvas.text(arrow, line, &sign)?;
            ui.canvas.text(speed, line, &value)?;
        }
        Ok(())
    }
}
