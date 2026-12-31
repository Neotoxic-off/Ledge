//! The files an app opened lately, as its own right-click menu lists them.
//!
//! The entries that an app adds itself ("New window", ...) are stored in a format that Microsoft does
//! not document: Ledge does not read them. File names are private: never write them to a log.

use std::path::PathBuf;

use windows::{
    Win32::UI::Shell::{
        ADLT_RECENT, ApplicationDocumentLists, Common::IObjectArray, IApplicationDocumentLists,
        IShellItem, SIGDN_FILESYSPATH,
    },
    core::HSTRING,
};

use crate::{
    Result,
    apps::AppId,
    interop::{create_object, take_string},
};

/// Lists at most `count` files, the latest first. Read it only when the user opens the menu.
///
/// # Errors
/// Fails when Windows does not know the app.
pub fn recent_files(app: &AppId, count: u32) -> Result<Vec<PathBuf>> {
    let lists: IApplicationDocumentLists = create_object(&ApplicationDocumentLists)?;
    // SAFETY: the id is null-terminated and outlives the call.
    unsafe { lists.SetAppID(&HSTRING::from(app.0.as_str())) }?;
    // SAFETY: takes no pointer.
    let entries: IObjectArray = unsafe { lists.GetList(ADLT_RECENT, count) }?;
    // SAFETY: only reads.
    let length = unsafe { entries.GetCount() }?;
    Ok((0..length)
        .filter_map(|index| path_at(&entries, index))
        .collect())
}

/// `None` for a web page or another entry that is not a file.
fn path_at(entries: &IObjectArray, index: u32) -> Option<PathBuf> {
    // SAFETY: takes no pointer; a wrong index makes the call fail.
    let item: IShellItem = unsafe { entries.GetAt(index) }.ok()?;
    // SAFETY: the returned string is freed by `take_string`.
    let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    Some(PathBuf::from(take_string(path)))
}
