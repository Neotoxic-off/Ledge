//! The pill with the icons that programs put next to the clock.

use ledge_win::{Result, tray::TrayButton};

use super::{
    content::PillAction,
    entry::{Entry, Sign, draw_entries, width_of},
    status::StatusAction,
};
use crate::{features::TrayItem, ui::Ui};

const UNFOLD: char = '\u{E76B}';
const FOLD: char = '\u{E76C}';
/// The icons that stay visible while the others are folded.
const ALWAYS_SHOWN: usize = 3;

#[derive(Clone, PartialEq)]
pub struct TrayPill {
    pub items: Vec<TrayItem>,
    /// All the icons are shown, not only the first ones.
    pub is_open: bool,
}

impl TrayPill {
    pub fn width(&self) -> f32 {
        width_of(&self.entries())
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>) -> Result<()> {
        draw_entries(ui, &self.entries(), 0.0)
    }

    fn entries(&self) -> Vec<Entry> {
        // Folding a single icon would take as much room as showing it.
        let must_fold = self.items.len() > ALWAYS_SHOWN + 1;
        let shown = if must_fold && !self.is_open {
            ALWAYS_SHOWN
        } else {
            self.items.len()
        };
        let (icon, name) = if self.is_open {
            (FOLD, "Show fewer icons".to_owned())
        } else {
            (
                UNFOLD,
                format!("Show {} more icons", self.items.len() - shown),
            )
        };
        let fold = Entry::new(PillAction::ToggleTray, &name, Sign::Symbol(icon));
        let icons = self.items.iter().take(shown).map(|item| {
            let click = StatusAction::ClickTray(item.key, TrayButton::Left);
            let picture = Sign::Picture(item.image.clone());
            Entry::new(PillAction::Status(click), &item.name, picture)
        });
        must_fold.then_some(fold).into_iter().chain(icons).collect()
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::tray::TrayKey;

    use super::*;

    #[test]
    fn extra_icons_are_folded() {
        let icons = |count: u128| (0..count).map(|id| TrayItem::plain(TrayKey::Guid(id)));
        let shown = |count, is_open| {
            let pill = TrayPill {
                items: icons(count).collect(),
                is_open,
            };
            pill.entries().len()
        };
        assert_eq!(
            (shown(4, false), shown(6, false), shown(6, true)),
            (4, 4, 7)
        );
    }
}
