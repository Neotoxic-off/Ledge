//! The pill with the icons that programs put next to the clock.

use ledge_win::{Result, tray::TrayButton};

use super::{
    content::PillAction,
    entry::{Entry, Sign, draw_entries, width_of},
    status::StatusAction,
};
use crate::{
    features::{Pinning, TrayItem, unfolded},
    ui::Ui,
};

const UNFOLD: char = '\u{E76B}';
const FOLD: char = '\u{E76C}';

#[derive(Clone, PartialEq)]
pub struct TrayPill {
    pub items: Vec<TrayItem>,
    /// The icons that the user chose are never folded.
    pub pinning: Pinning,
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
        let count = self.items.len();
        let must_fold = self.pinning == Pinning::Usual && unfolded(count) < count;
        let shown = if must_fold && !self.is_open {
            unfolded(count)
        } else {
            count
        };
        let (icon, name) = if self.is_open {
            (FOLD, "Show fewer icons".to_owned())
        } else {
            (UNFOLD, format!("Show {} more icons", count - shown))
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
        let shown = |count, is_open, pinning| {
            let pill = TrayPill {
                items: icons(count).collect(),
                pinning,
                is_open,
            };
            pill.entries().len()
        };
        let usual = |count, is_open| shown(count, is_open, Pinning::Usual);
        assert_eq!(
            (usual(4, false), usual(6, false), usual(6, true)),
            (4, 4, 7)
        );
        assert_eq!(shown(6, false, Pinning::Chosen), 6);
    }
}
