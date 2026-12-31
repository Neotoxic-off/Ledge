//! The tools of Ledge in the bar: notes, calendar, timer and the others, each one a click away.

use ledge_win::Result;

use super::{
    content::PillAction,
    entry::{Entry, draw_entries, width_of},
};
use crate::{
    features::PanelKind,
    ui::{Ui, sign_of},
};

/// Two equal contents look the same, so nothing is redrawn.
#[derive(Clone, PartialEq)]
pub struct ToolsPill {
    pub tools: Vec<ToolSign>,
}

/// One tool, with how much waits in it for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSign {
    pub panel: PanelKind,
    pub waiting: usize,
}

impl ToolsPill {
    fn entries(&self) -> Vec<Entry> {
        let entry = |tool: &ToolSign| {
            let symbol = sign_of(tool.panel);
            Entry::counted(tool.panel, tool.panel.label(), symbol, tool.waiting)
        };
        self.tools.iter().map(entry).collect()
    }

    pub fn width(&self) -> f32 {
        width_of(&self.entries())
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>) -> Result<()> {
        draw_entries(ui, &self.entries(), 0.0)
    }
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
        let tools = vec![sign(0), sign(3)];
        let entries = ToolsPill { tools }.entries();
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Mail", "Mail, 3 new"]);
    }
}
