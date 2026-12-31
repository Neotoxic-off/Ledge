//! The row that uninstalls Ledge. One click never does: a second one, elsewhere, must agree.

use ledge_win::{Result, canvas::Rect};

use super::{
    draw::{control, draw_name},
    groups::detail_of,
    rows::Row,
    view::SettingsAction,
};
use crate::{
    ui::{Slot, Ui},
    uninstall,
};

const BUTTON: f32 = 96.0;
const GAP: f32 = 4.0;

#[derive(Debug, Default, PartialEq, Eq)]
pub enum Leaving {
    #[default]
    Idle,
    /// The first click was made.
    Asked,
    /// Why the program that uninstalls did not start.
    Failed(String),
}

impl Leaving {
    /// Returns whether there was something to give up.
    pub fn cancel(&mut self) -> bool {
        let was_asked = *self == Self::Asked;
        *self = Self::Idle;
        was_asked
    }

    /// Returns whether another window takes over. Without a first click nothing happens.
    pub fn confirm(&mut self) -> bool {
        if !self.cancel() {
            return false;
        }
        match uninstall::start() {
            Ok(()) => true,
            Err(error) => {
                *self = Self::Failed(format!("It did not start: {error}"));
                false
            }
        }
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, SettingsAction>, area: Rect) -> Result<()> {
        let detail = match self {
            Self::Idle => detail_of(Row::Uninstall),
            Self::Asked => "A window then asks what to keep",
            Self::Failed(problem) => problem,
        };
        draw_name(ui, area, Row::Uninstall.label(), detail)?;
        let place = control(area, BUTTON);
        if *self != Self::Asked {
            return ui.button(Slot {
                area: place,
                name: "Uninstall",
                action: SettingsAction::AskUninstall,
            });
        }
        // It takes the place and the focus of the first button, so that a double click changes
        // nothing.
        ui.button(Slot {
            area: place,
            name: "Cancel",
            action: SettingsAction::KeepLedge,
        })?;
        ui.danger_button(Slot {
            area: Rect::new(place.x - BUTTON - GAP, place.y, BUTTON, place.height),
            name: "Continue",
            action: SettingsAction::Uninstall,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_starts_without_a_first_click() {
        let mut leaving = Leaving::Idle;
        assert!(!leaving.confirm());
        assert_eq!(leaving, Leaving::Idle);
        leaving = Leaving::Asked;
        assert!(leaving.cancel());
        assert!(!leaving.confirm());
        assert!(!leaving.cancel());
    }
}
