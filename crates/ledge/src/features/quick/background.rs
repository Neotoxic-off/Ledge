//! The icons of the programs that run without a window, and the choice of those that the bar shows.

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{draw::QuickUi, view::QuickAction};
use crate::{
    features::TrayItem,
    ui::{Slot, draw_icon},
};

const HEAD: f32 = 28.0;
const CELL: f32 = 40.0;
const ICON: f32 = 24.0;
/// As many cells as the panel is wide.
const COLUMNS: usize = 8;
const PIN_BUTTON: f32 = 84.0;
/// An icon that is not in the bar, while the user chooses.
const UNPINNED: f32 = 0.45;
/// Shown for a program without a picture.
const UNKNOWN_APP: char = '\u{ECAA}';

#[derive(Clone, PartialEq)]
pub struct BackgroundIcon {
    pub item: TrayItem,
    /// The bar shows it.
    pub is_pinned: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Background {
    pub icons: Vec<BackgroundIcon>,
    /// A click chooses what the bar shows, instead of going to the program.
    pub is_pinning: bool,
}

impl Background {
    /// The room for at most this many rows of icons. `None` without icons.
    pub fn height(&self, most_rows: usize) -> Option<f32> {
        let rows = self.icons.chunks(COLUMNS).take(most_rows);
        (!self.icons.is_empty()).then(|| HEAD + rows.map(|_| CELL).sum::<f32>())
    }

    pub fn draw(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        let (words, button) = if self.is_pinning {
            ("Click the icons to keep in the bar", "Done")
        } else {
            ("In the background", "Pin icons")
        };
        let label = Rect::new(area.x, area.y, area.width - PIN_BUTTON, HEAD);
        ui.note(words, label, Align::Left)?;
        let pin = Slot {
            area: Rect::new(label.right(), area.y, PIN_BUTTON, HEAD),
            name: button,
            action: QuickAction::TogglePinning,
        };
        ui.segment(pin, self.is_pinning)?;
        let mut cell = Rect::new(area.x, label.bottom(), CELL, CELL);
        for row in self.icons.chunks(COLUMNS) {
            for icon in row {
                self.draw_icon(ui, cell, icon)?;
                cell.x += CELL;
            }
            cell = Rect::new(area.x, cell.bottom(), CELL, CELL);
        }
        Ok(())
    }

    fn draw_icon(&self, ui: &mut QuickUi<'_, '_>, area: Rect, icon: &BackgroundIcon) -> Result<()> {
        let slot = Slot {
            area,
            name: &icon.item.name,
            action: QuickAction::TrayIcon(icon.item.key),
        };
        let opacity = if self.is_pinning {
            ui.quiet_choice(slot, icon.is_pinned);
            if icon.is_pinned { 1.0 } else { UNPINNED }
        } else {
            ui.region(slot);
            1.0
        };
        match &icon.item.image {
            Some(image) => {
                ui.canvas
                    .image(image, area.inset((CELL - ICON) / 2.0), opacity);
                Ok(())
            }
            None => draw_icon(
                ui.canvas,
                UNKNOWN_APP,
                area,
                ui.theme.text.with_alpha(opacity),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::tray::TrayKey;

    use super::*;

    #[test]
    fn the_height_follows_the_rows_up_to_a_limit() {
        let height = |count: u128, most_rows| {
            let icon = |id| BackgroundIcon {
                item: TrayItem::plain(TrayKey::Guid(id)),
                is_pinned: false,
            };
            let background = Background {
                icons: (0..count).map(icon).collect(),
                is_pinning: false,
            };
            background.height(most_rows)
        };
        assert_eq!(height(0, 2), None);
        assert_eq!(height(8, 2), Some(HEAD + CELL));
        assert_eq!(height(9, 2), Some(HEAD + 2.0 * CELL));
        assert_eq!(height(17, 2), Some(HEAD + 2.0 * CELL));
        assert_eq!(height(17, usize::MAX), Some(HEAD + 3.0 * CELL));
    }
}
