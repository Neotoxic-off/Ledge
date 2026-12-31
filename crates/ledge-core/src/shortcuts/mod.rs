//! Keyboard shortcuts: text such as `Win+Alt+M`, defaults and duplicates.

mod action;
mod key;
mod shortcut;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::Serialize;

pub use action::{Action, DesktopUse};
pub use key::{Key, Modifiers};
pub use shortcut::{Shortcut, ShortcutError};

/// The shortcut of each action. Only the changes are stored, `null` for an action without a shortcut.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Shortcuts(BTreeMap<Action, Option<Shortcut>>);

impl Shortcuts {
    #[must_use]
    pub fn get(&self, action: Action) -> Option<Shortcut> {
        match self.0.get(&action) {
            Some(changed) => *changed,
            None => action.default_shortcut(),
        }
    }

    /// Changes a shortcut; `None` switches it off.
    pub fn set(&mut self, action: Action, shortcut: Option<Shortcut>) {
        if shortcut == action.default_shortcut() {
            self.0.remove(&action);
        } else {
            self.0.insert(action, shortcut);
        }
    }

    /// The actions that have a shortcut.
    pub fn assigned(&self) -> impl Iterator<Item = (Action, Shortcut)> {
        Action::ALL
            .iter()
            .filter_map(|action| Some((*action, self.get(*action)?)))
    }

    /// The shortcuts given to several actions.
    #[must_use]
    pub fn duplicates(&self) -> BTreeMap<Shortcut, Vec<Action>> {
        let mut actions: BTreeMap<Shortcut, Vec<Action>> = BTreeMap::new();
        for (action, shortcut) in self.assigned() {
            actions.entry(shortcut).or_default().push(action);
        }
        actions.retain(|_, sharing| sharing.len() > 1);
        actions
    }
}
