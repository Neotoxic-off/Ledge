//! The icons that programs put next to the clock of Windows.
//!
//! Windows has no call to list them. Programs send their icon to the first window of the class of the
//! taskbar, so Ledge keeps a hidden one in front of Explorer's, remembers what passes, and hands every
//! message on: Explorer always knows as much as before, and nothing has to be restored.
//!
//! The first taskbar also tells programs where the taskbar buttons are, so the same window receives the
//! progress and the badges that they show there: see `band`.
//!
//! Another bar can do the same. The one in front stays in front: Ledge then stops listing icons and
//! says so, instead of fighting for the place.

mod band;
mod click;
mod host;
mod lent;
mod message;
mod place;
mod sign;
mod table;
mod window;

pub use click::TrayButton;
pub use host::TrayHost;
pub(crate) use place::is_own_announcement;
pub use sign::{AppProgress, AppSign, AppSigns, ProgressState};

use std::path::Path;

use crate::{
    apps::Icon,
    process::Process,
    windows_list::{WindowId, process_of},
};

/// Identifies an icon while its program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayKey {
    Guid(u128),
    Window { owner: WindowId, id: u32 },
}

impl TrayKey {
    /// A name that stays the same when the program starts again, as far as the program allows it.
    #[must_use]
    pub fn lasting_name(self) -> String {
        match self {
            Self::Guid(guid) => format!("{guid:032x}"),
            Self::Window { owner, id } => {
                let process = Process::open(process_of(owner.handle())).ok();
                let path = process.and_then(|process| process.path());
                // Without its folder: an update often moves a program to another one.
                let file = path.as_deref().and_then(Path::file_name);
                let program = file.unwrap_or_default().to_string_lossy().to_lowercase();
                format!("{program}#{id}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayIcon {
    pub key: TrayKey,
    /// Written by another program: clean it before showing it. It can be empty.
    pub tip: String,
    pub icon: Option<Icon>,
}

/// Whether Ledge receives the icons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TrayPresence {
    #[default]
    Listening,
    /// Another bar receives them first.
    OtherBar,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_an_icon_does_not_depend_on_its_window() {
        assert!(TrayKey::Guid(10).lasting_name().ends_with("0a"));
        let gone = TrayKey::Window {
            owner: WindowId::from_number(0),
            id: 3,
        };
        assert_eq!(gone.lasting_name(), "#3");
    }
}
