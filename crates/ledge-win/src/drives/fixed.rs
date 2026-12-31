//! The drives that stay in the PC. A disk that sleeps answers late: use them from a worker thread.

use std::path::Path;

use windows::Win32::{
    Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_FIXED,
    UI::Shell::FOLDERID_Windows,
};

use super::{DriveLetter, letters, space_of};
use crate::{
    Result,
    apps::{LaunchTarget, launch},
    files::known_folder,
};

/// Sizes are in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedDrive {
    pub letter: DriveLetter,
    pub free: u64,
    pub total: u64,
    /// Windows is on it.
    pub is_system: bool,
}

/// The fixed drives, in the order of their letters. One that is locked is left out.
///
/// # Errors
/// Fails when Windows does not say where it is.
pub fn fixed() -> Result<Vec<FixedDrive>> {
    let windows = known_folder(&FOLDERID_Windows)?;
    Ok(letters()
        .filter_map(|letter| read(letter, &windows))
        .collect())
}

/// Shows a drive in Explorer.
///
/// # Errors
/// Fails when the drive is gone.
pub fn open(letter: DriveLetter) -> Result<()> {
    launch(LaunchTarget::File {
        path: &letter.root(),
        arguments: &[],
    })
}

fn read(letter: DriveLetter, windows: &Path) -> Option<FixedDrive> {
    let path = letter.root_name();
    // SAFETY: the path outlives the call.
    if unsafe { GetDriveTypeW(&path) } != DRIVE_FIXED {
        return None;
    }
    let (free, total) = space_of(letter).ok()?;
    Some(FixedDrive {
        letter,
        free,
        total,
        is_system: windows.starts_with(letter.root()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_on_one_drive_that_is_partly_full() -> Result<()> {
        let drives = fixed()?;
        let system: Vec<&FixedDrive> = drives.iter().filter(|drive| drive.is_system).collect();
        assert_eq!(system.len(), 1);
        assert!(system.iter().all(|drive| drive.free < drive.total));
        Ok(())
    }
}
