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

use crate::{apps::Icon, windows_list::WindowId};

/// Identifies an icon while its program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayKey {
    Guid(u128),
    Window { owner: WindowId, id: u32 },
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
