//! The page that F1 shows over a panel: its keys.

use ledge_win::{Result, canvas::Rect};

use super::PanelSize;
use crate::ui::{Rows, TextRole, Ui};

const PADDING: f32 = 20.0;
const TITLE: f32 = 36.0;
const ROW: f32 = 24.0;
const KEY_WIDTH: f32 = 112.0;

/// A key, or several, and what it does in a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyHint {
    pub keys: &'static str,
    pub effect: &'static str,
}

impl KeyHint {
    pub const fn new(keys: &'static str, effect: &'static str) -> Self {
        Self { keys, effect }
    }
}

/// What the panel layer does by itself in every panel.
const COMMON: [KeyHint; 5] = [
    KeyHint::new("Tab", "Next control"),
    KeyHint::new("Enter, Space", "Use the control"),
    KeyHint::new("PgUp, PgDn", "Scroll, or change page"),
    KeyHint::new("Esc", "Close"),
    KeyHint::new("F1", "Show or hide this page"),
];

pub fn draw_keys<A>(ui: &Ui<'_, '_, A>, size: PanelSize, hints: &[KeyHint]) -> Result<()> {
    let mut rows = Rows::new(size.area().inset(PADDING), 0.0);
    ui.text("Keys", rows.row(TITLE), TextRole::Title)?;
    for hint in hints.iter().chain(&COMMON) {
        let row = rows.row(ROW);
        let effect = Rect::new(row.x + KEY_WIDTH, row.y, row.width - KEY_WIDTH, row.height);
        ui.text(hint.keys, row, TextRole::Strong)?;
        ui.text(hint.effect, effect, TextRole::Label)?;
    }
    Ok(())
}
