//! The tools of Ledge in the bar: notes, calendar, timer and the others, each one a click away.

use jiff::civil::Date;
use ledge_win::{Result, canvas::Rect};

use super::{
    apps::{Moment, foot_of, slots, slots_width},
    content::PillAction,
    entry::{badge_text, draw_badge},
    layout::SLOT_INSET,
};
use crate::{
    features::PanelKind,
    ui::{Slot, Ui, draw_tile},
};

/// Two equal contents look the same, so nothing is redrawn.
#[derive(Clone, PartialEq)]
pub struct ToolsPill {
    pub tools: Vec<ToolSign>,
    /// The icon of the calendar shows it.
    pub today: Date,
}

/// One tool, with how much waits in it for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSign {
    pub panel: PanelKind,
    pub waiting: usize,
}

impl ToolSign {
    /// What screen readers and the name bubble say.
    fn name(self) -> String {
        let name = self.panel.label();
        match self.waiting {
            0 => name.to_owned(),
            count => format!("{name}, {} new", badge_text(count)),
        }
    }
}

impl ToolsPill {
    pub fn width(&self) -> f32 {
        slots_width(self.tools.len())
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>, moment: Moment<'_>) -> Result<()> {
        for (tool, slot) in self.tools.iter().zip(slots()) {
            draw_tool(ui, *tool, (slot, foot_of(slot, moment, 0.0)))?;
        }
        Ok(())
    }
}

fn draw_tool(
    ui: &mut Ui<'_, '_, PillAction>,
    tool: ToolSign,
    (slot, icon): (Rect, Rect),
) -> Result<()> {
    ui.region(Slot {
        area: slot.inset(SLOT_INSET),
        name: &tool.name(),
        action: PillAction::TogglePanel(tool.panel),
    });
    draw_tile(ui.canvas, tool.panel, icon)?;
    if tool.waiting == 0 {
        return Ok(());
    }
    draw_badge(ui, &badge_text(tool.waiting), slot.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_says_what_waits_in_it() {
        let sign = |waiting| ToolSign {
            panel: PanelKind::Mail,
            waiting,
        };
        assert_eq!(sign(0).name(), "Mail");
        assert_eq!(sign(3).name(), "Mail, 3 new");
    }
}
