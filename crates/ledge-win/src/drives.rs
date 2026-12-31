//! The fixed drives of the PC. A disk that sleeps answers late: use them from a worker thread.

use std::path::Path;

use windows::{
    Win32::{
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
        System::WindowsProgramming::DRIVE_FIXED,
        UI::Shell::FOLDERID_Windows,
    },
    core::HSTRING,
};

use crate::{
    Result,
    apps::{LaunchTarget, launch},
    files::known_folder,
};

/// Sizes are in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drive {
    pub letter: char,
    pub free: u64,
    pub total: u64,
    /// Windows is on it.
    pub is_system: bool,
}

/// The fixed drives, in the order of their letters. One that is locked is left out.
///
/// # Errors
/// Fails when Windows does not say where it is.
pub fn fixed() -> Result<Vec<Drive>> {
    let windows = known_folder(&FOLDERID_Windows)?;
    // SAFETY: takes no argument and only reads.
    let present = unsafe { GetLogicalDrives() };
    Ok(letters(present)
        .filter_map(|letter| read(letter, &windows))
        .collect())
}

/// Shows a drive in Explorer.
///
/// # Errors
/// Fails when the drive is gone.
pub fn open(letter: char) -> Result<()> {
    launch(LaunchTarget::File {
        path: Path::new(&root(letter)),
        arguments: &[],
    })
}

/// One bit for each letter, from A on.
fn letters(present: u32) -> impl Iterator<Item = char> {
    ('A'..='Z')
        .enumerate()
        .filter(move |(bit, _)| present & (1 << bit) != 0)
        .map(|(_, letter)| letter)
}

fn root(letter: char) -> String {
    format!(r"{letter}:\")
}

fn read(letter: char, windows: &Path) -> Option<Drive> {
    let root = root(letter);
    let path = HSTRING::from(&root);
    // SAFETY: the path outlives the call.
    if unsafe { GetDriveTypeW(&path) } != DRIVE_FIXED {
        return None;
    }
    let (mut free, mut total) = (0, 0);
    // SAFETY: the path and the two sizes outlive the call.
    unsafe { GetDiskFreeSpaceExW(&path, None, Some(&raw mut total), Some(&raw mut free)) }.ok()?;
    Some(Drive {
        letter,
        free,
        total,
        is_system: windows.starts_with(&root),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bit_is_a_letter() {
        assert_eq!(letters(0).count(), 0);
        assert_eq!(letters(0b1101).collect::<String>(), "ACD");
        assert_eq!(letters(1 << 25).collect::<String>(), "Z");
    }

    #[test]
    fn windows_is_on_one_drive_that_is_partly_full() -> Result<()> {
        let drives = fixed()?;
        let system: Vec<&Drive> = drives.iter().filter(|drive| drive.is_system).collect();
        assert_eq!(system.len(), 1);
        assert!(system.iter().all(|drive| drive.free < drive.total));
        Ok(())
    }
}
