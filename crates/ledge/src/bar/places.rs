//! Where the parts of the bar are on the screen.

use std::collections::HashMap;

use ledge_win::{surface::Bounds, windows_list::WindowId};

use super::{
    Bar, PillKind,
    content::{Content, PillAction},
    pill::Pill,
};
use crate::{desktop::AppKey, features::PanelKind, panel::Origin};

impl Bar {
    /// The part of the pill that belongs to an app, over the whole height of the bar.
    pub(super) fn icon_of(&self, key: &AppKey) -> Option<Bounds> {
        let pill = self.pills.iter().find(|pill| pill.kind == PillKind::Apps)?;
        let Some(Content::Apps(shown)) = pill.content() else {
            return None;
        };
        let index = shown.apps.iter().position(|app| app.key == *key)?;
        let wanted = PillAction::ActivateApp(index);
        let (_, icon) = pill.places().find(|(action, _)| *action == wanted)?;
        Some(Bounds {
            x: icon.x,
            width: icon.width,
            ..pill.resting_place()
        })
    }

    /// The pill of this kind, or another one when it is not there.
    pub(super) fn visible_pill(&self, kind: PillKind) -> Option<&Pill> {
        let mut shown = self.pills.iter().filter(|pill| pill.has_content());
        let wanted = shown.clone().find(|pill| pill.kind == kind);
        wanted.or_else(|| shown.next_back())
    }

    /// Where a panel grows from: the button that opens it, in this pill if it has one, or the pill.
    pub fn origin(&self, panel: PanelKind, kind: PillKind) -> Option<Origin<'_>> {
        let mut buttons: Vec<(PillKind, Bounds)> = self
            .pills
            .iter()
            .filter(|pill| pill.has_content())
            .filter_map(|pill| Some((pill.kind, button_of(pill, panel)?)))
            .collect();
        buttons.sort_by_key(|(pill, _)| *pill != kind);
        if let Some(&(pill, button)) = buttons.first() {
            return Some(self.origin_in(pill, button, panel));
        }
        let pill = self.visible_pill(kind)?;
        Some(self.origin_in(pill.kind, pill.resting_place(), panel))
    }

    /// The pill, with those that share its island.
    fn island_of(&self, kind: PillKind) -> Option<Bounds> {
        let island = self
            .islands()
            .into_iter()
            .find(|kinds| kinds.contains(&kind))?;
        let mut places = self
            .pills
            .iter()
            .filter(|pill| island.contains(&pill.kind))
            .map(Pill::resting_place);
        let first = places.next()?;
        Some(places.fold(first, |whole, next| Bounds {
            width: next.x.saturating_add_unsigned(next.width).abs_diff(whole.x),
            ..whole
        }))
    }

    /// Every panel but a menu is its pill grown large.
    fn origin_in(&self, kind: PillKind, part: Bounds, panel: PanelKind) -> Origin<'_> {
        let is_menu = matches!(panel, PanelKind::PillMenu | PanelKind::Languages);
        Origin {
            grown: (!is_menu).then(|| self.island_of(kind)).flatten(),
            ..self.origin_at(Some(kind), part)
        }
    }

    /// The same for the menu of an app, which grows from its icon.
    pub fn icon_origin(&self, app: &AppKey) -> Option<Origin<'_>> {
        Some(self.origin_at(None, self.icon_of(app)?))
    }

    fn origin_at(&self, pill: Option<PillKind>, bounds: Bounds) -> Origin<'_> {
        Origin {
            monitor: &self.monitor,
            edge: self.edge,
            pill,
            bounds,
            grown: None,
            bar: self.dock.surface().window_id(),
        }
    }

    /// The place of the icon of every open window, in real pixels.
    pub fn window_icons(&self) -> HashMap<WindowId, Bounds> {
        let mut icons = HashMap::new();
        for pill in &self.pills {
            let Some(Content::Apps(shown)) = pill.content() else {
                continue;
            };
            for (action, place) in pill.places() {
                if let PillAction::ActivateApp(index) = action
                    && let Some(app) = shown.apps.get(index)
                {
                    icons.extend(app.windows.iter().map(|&window| (window, place)));
                }
            }
        }
        icons
    }
}

/// The button that opens a panel, over the whole height of the bar.
fn button_of(pill: &Pill, panel: PanelKind) -> Option<Bounds> {
    let wanted = PillAction::TogglePanel(panel);
    let (_, button) = pill.places().find(|(action, _)| *action == wanted)?;
    Some(Bounds {
        x: button.x,
        width: button.width,
        ..pill.resting_place()
    })
}
