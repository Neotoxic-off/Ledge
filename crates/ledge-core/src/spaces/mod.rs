//! Spaces and the saved session: which windows to open or reuse, and where to put them.

mod collection;
mod placement;
mod plan;
#[cfg(test)]
mod tests;

use jiff::civil::DateTime;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use collection::{Screen, add_window, first_free_number, ready_made};
pub use placement::{Placement, WindowState};
pub use plan::{OpenWindow, WindowAction, plan};

use crate::identity::AppId;
use crate::text::WebLink;

/// What to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    App {
        id: AppId,
        #[serde(default)]
        arguments: Vec<String>,
    },
    WebPage {
        url: WebLink,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub target: Target,
    pub title: String,
    pub placement: Placement,
}

/// The digit of Win+Alt+1 to Win+Alt+9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct SpaceNumber(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a space has a number from 1 to 9")]
pub struct InvalidSpaceNumber;

impl TryFrom<u8> for SpaceNumber {
    type Error = InvalidSpaceNumber;

    fn try_from(number: u8) -> Result<Self, InvalidSpaceNumber> {
        let is_valid = (1..=9).contains(&number);
        is_valid.then_some(Self(number)).ok_or(InvalidSpaceNumber)
    }
}

impl From<SpaceNumber> for u8 {
    fn from(number: SpaceNumber) -> Self {
        number.0
    }
}

choices! {
    /// What happens to notifications while a space is in use.
    #[derive(Default)]
    SpaceNotifications {
        #[default]
        Show => "Show notifications",
        Hold => "Hold notifications back",
    }
}

/// A named set of windows, opened together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub name: String,
    pub number: Option<SpaceNumber>,
    pub windows: Vec<SavedWindow>,
    #[serde(default)]
    pub notifications: SpaceNotifications,
}

/// One sign-in of the user, given by Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignIn(pub u64);

/// The windows that were open the last time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub saved_at: DateTime,
    pub sign_in: SignIn,
    pub windows: Vec<SavedWindow>,
}

impl Session {
    /// True once the user has signed in again, when there is something to restore.
    #[must_use]
    pub fn can_be_offered(&self, current: SignIn) -> bool {
        self.sign_in != current && !self.windows.is_empty()
    }
}
