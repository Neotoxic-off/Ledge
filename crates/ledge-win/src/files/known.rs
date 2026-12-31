//! Folders that Windows or Steam choose, and the space left in them.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::Registry::RRF_RT_REG_SZ,
        UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::{HSTRING, w},
};

use crate::{Result, interop::take_string, registry};

/// The Downloads folder of the user, wherever it was moved.
///
/// # Errors
/// Fails when Windows does not know the folder.
pub fn downloads_folder() -> Result<PathBuf> {
    let folder = FOLDERID_Downloads;
    // SAFETY: `folder` outlives the call; Windows allocates the text for the caller.
    let path = unsafe { SHGetKnownFolderPath(&raw const folder, KF_FLAG_DEFAULT, None) }?;
    Ok(PathBuf::from(take_string(path)))
}

/// Where Steam is installed, or `None` without Steam.
///
/// # Errors
/// Fails when the registry cannot be read.
pub fn steam_folder() -> Result<Option<PathBuf>> {
    let key = w!(r"Software\Valve\Steam");
    let value = registry::read(key, &HSTRING::from("SteamPath"), RRF_RT_REG_SZ)?;
    Ok(value.map(|bytes| PathBuf::from(registry::text(&bytes))))
}

/// The bytes the user may still write in the volume of `folder`.
///
/// # Errors
/// Fails when the folder does not exist.
pub fn free_space(folder: &Path) -> Result<u64> {
    let mut available = 0;
    // SAFETY: the path is null-terminated and `available` outlives the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&raw mut available), None, None) }?;
    Ok(available)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_needs_an_existing_folder() -> Result<()> {
        assert!(free_space(&std::env::temp_dir())? > 0);
        assert!(free_space(Path::new(r"C:\Ledge.Test\missing")).is_err());
        Ok(())
    }
}
