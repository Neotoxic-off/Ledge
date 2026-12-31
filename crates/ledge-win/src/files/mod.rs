//! Folders that Windows knows by name.

mod known;

use std::path::PathBuf;

use windows::{
    Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    core::GUID,
};

pub use known::{downloads_folder, free_space, steam_folder};

use crate::{Result, interop::take_string};

pub(crate) fn known_folder(folder: &GUID) -> Result<PathBuf> {
    // SAFETY: the id outlives the call; the returned string is freed by `take_string`.
    let path = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }?;
    Ok(PathBuf::from(take_string(path)))
}
