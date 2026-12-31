//! The installed apps: their list, their icons and how to start them.

pub(crate) mod command_line;
mod icon;
mod launch;
mod open_with;
pub(crate) mod pixels;
mod shortcut;

use std::path::PathBuf;

use windows::{
    Win32::{
        Storage::EnhancedStorage::PKEY_Link_TargetParsingPath,
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
            KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
            SIGDN_PARENTRELATIVEPARSING,
        },
    },
    core::Interface,
};

pub use icon::{IconSize, app_icon, file_icon, window_icon};
pub use launch::{LaunchTarget, launch};
pub use open_with::open_with;
pub use pixels::Icon;
pub(crate) use pixels::from_icon as icon_pixels;

use crate::{
    Result,
    interop::{ensure_com, take_string},
};

/// The Application User Model ID of an app. Windows makes one up from the path of classic programs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppId(pub String);

/// One entry of the Start menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub id: AppId,
    pub name: String,
    /// The executable of a classic program, or `None` for a packaged app.
    pub program: Option<PathBuf>,
}

/// Lists the installed apps. It takes a noticeable time: call it from a worker thread.
///
/// # Errors
/// Fails when the shell cannot open its folder of apps.
pub fn list() -> Result<Vec<App>> {
    ensure_com()?;
    // SAFETY: the folder id is a static value and COM is started.
    let folder: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }?;
    // SAFETY: the handler id is a static value.
    let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems) }?;
    let mut apps = Vec::new();
    while let Some(item) = next(&items)? {
        apps.extend(describe(&item));
    }
    Ok(apps)
}

fn next(items: &IEnumShellItems) -> Result<Option<IShellItem>> {
    let mut slot = [None];
    // SAFETY: `slot` outlives the call, which receives its length.
    unsafe { items.Next(&mut slot, None) }?;
    let [item] = slot;
    Ok(item)
}

/// `None` for an entry without a name or an id, which could not be shown or started.
fn describe(item: &IShellItem) -> Option<App> {
    // SAFETY: the returned string is freed by `take_string`.
    let name = take_string(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok()?);
    // SAFETY: the returned string is freed by `take_string`.
    let id = take_string(unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }.ok()?);
    Some(App {
        id: AppId(id),
        name,
        program: link_target(item),
    })
}

pub(crate) fn link_target(item: &IShellItem) -> Option<PathBuf> {
    let details: IShellItem2 = item.cast().ok()?;
    // SAFETY: the key is a static value; the returned string is freed by `take_string`.
    let path = unsafe { details.GetString(&PKEY_Link_TargetParsingPath) }.ok()?;
    Some(PathBuf::from(take_string(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_apps_have_names_ids_and_icons() -> Result<()> {
        let apps = list()?;
        assert!(apps.len() > 10);
        assert!(apps.iter().all(|app| !app.id.0.is_empty()));
        let settings = AppId(
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
                .into(),
        );
        assert!(apps.iter().any(|app| app.id == settings));
        let icon = app_icon(&settings, IconSize(48))?;
        assert!(icon.pixels.iter().any(|&byte| byte != 0));
        Ok(())
    }
}
