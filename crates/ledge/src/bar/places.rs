//! Where the parts of the bar are on the screen.

use std::collections::HashMap;

use ledge_win::{surface::Bounds, windows_list::WindowId};

use super::{
    Bar, PillKind,
    content::{Content, PillAction},
    pill::Pill,
};
use crate::{desktop::AppKey, panel::Origin};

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

    /// Where a pill is on the screen, for the panel that grows from it.
    pub fn origin(&self, kind: PillKind) -> Option<Origin<'_>> {
        let pill = self.visible_pill(kind)?;
        Some(self.origin_at(Some(pill.kind), pill.resting_place()))
    }

    /// The same for the menu of an app, which grows from its icon.
    pub fn icon_origin(&self, app: &AppKey) -> Option<Origin<'_>> {
        Some(self.origin_at(None, self.icon_of(app)?))
    }

    const fn origin_at(&self, pill: Option<PillKind>, bounds: Bounds) -> Origin<'_> {
        Origin {
            monitor: &self.monitor,
            edge: self.edge,
            pill,
            bounds,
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
