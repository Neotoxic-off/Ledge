//! Which icons of other programs the bar shows.

use ledge_core::identity::TrayIconId;
use ledge_win::tray::TrayKey;

use super::TrayItem;
use crate::preferences::Preferences;

/// The icons that stay in the bar while the others are folded.
const FIRST: usize = 3;

/// Who decides what the bar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinning {
    /// Ledge: the first icons.
    Usual,
    /// The user.
    Chosen,
}

/// How many of the icons the bar shows before the user chooses.
pub const fn unfolded(count: usize) -> usize {
    // Folding a single icon would take as much room as showing it.
    if count > FIRST + 1 { FIRST } else { count }
}

/// The pins of the user, or the icons that the bar shows without them.
pub fn pins_or_first(items: &[TrayItem], pins: Option<&[TrayIconId]>) -> Vec<TrayIconId> {
    if let Some(pins) = pins {
        return pins.to_vec();
    }
    let mut first: Vec<TrayIconId> = Vec::new();
    for item in items.iter().take(unfolded(items.len())) {
        if !first.contains(&item.id) {
            first.push(item.id.clone());
        }
    }
    first
}

/// Puts an icon in the bar, or takes it away.
pub fn toggle_pin(preferences: &Preferences, items: &[TrayItem], key: TrayKey) {
    let settings = preferences.get();
    let pins = toggled(items, settings.pinned_tray_icons.as_deref(), key);
    // `None` when the program has just closed.
    if pins.is_some() {
        preferences.change(|changed| changed.pinned_tray_icons = pins);
    }
}

/// The pins once an icon was clicked. Those of programs that do not run now are kept.
fn toggled(
    items: &[TrayItem],
    pins: Option<&[TrayIconId]>,
    key: TrayKey,
) -> Option<Vec<TrayIconId>> {
    let id = &items.iter().find(|item| item.key == key)?.id;
    let mut wanted = pins_or_first(items, pins);
    if wanted.contains(id) {
        wanted.retain(|pin| pin != id);
    } else {
        wanted.push(id.clone());
    }
    Some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(count: u128) -> Vec<TrayItem> {
        (0..count)
            .map(|id| TrayItem::plain(TrayKey::Guid(id)))
            .collect()
    }

    fn ids(items: &[TrayItem]) -> Vec<TrayIconId> {
        items.iter().map(|item| item.id.clone()).collect()
    }

    #[test]
    fn the_first_choice_starts_from_what_the_bar_shows() {
        let six = items(6);
        assert_eq!(pins_or_first(&six, None), ids(&six[..3]));
        let without = toggled(&six, None, TrayKey::Guid(0));
        assert_eq!(without, Some(ids(&six[1..3])));
        let with = toggled(&six, without.as_deref(), TrayKey::Guid(5));
        assert_eq!(with.map(|pins| pins.len()), Some(3));
    }

    #[test]
    fn the_pin_of_a_closed_program_is_kept() {
        let closed = TrayIconId("closed.exe#1".to_owned());
        let pins = [closed.clone()];
        let one = items(1);
        let both = toggled(&one, Some(&pins), TrayKey::Guid(0));
        assert_eq!(both, Some(vec![closed, one[0].id.clone()]));
        assert_eq!(toggled(&one, Some(&pins), TrayKey::Guid(9)), None);
    }

    #[test]
    fn two_icons_with_one_name_are_one_pin() {
        let twice = [items(1), items(1)].concat();
        assert_eq!(pins_or_first(&twice, None).len(), 1);
    }
}
