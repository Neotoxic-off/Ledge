//! The drives of the PC, and those that the user can take away: sticks, cards and external disks.

mod device;
mod eject;
mod fixed;

use std::{fmt, path::PathBuf};

use windows::{
    Win32::{
        Storage::FileSystem::{
            BusType1394, BusTypeUsb, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
            GetVolumeInformationW,
        },
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
            WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
        },
    },
    core::HSTRING,
};

pub use eject::{Ejection, eject};
pub use fixed::{FixedDrive, fixed, open};

use crate::{Result, interop::text_until_zero, process::windows_folder};

/// `MAX_PATH` with its terminating zero, which Windows asks for.
const LABEL_CAPACITY: usize = 261;

/// Shown as `E:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveLetter(pub char);

impl DriveLetter {
    /// The top folder of the drive.
    #[must_use]
    pub fn root(self) -> PathBuf {
        PathBuf::from(format!(r"{self}\"))
    }

    fn root_name(self) -> HSTRING {
        HSTRING::from(self.root().as_path())
    }
}

impl fmt::Display for DriveLetter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    /// A stick or a card.
    Removable,
    /// An external disk.
    Disk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub letter: DriveLetter,
    /// Written by whoever formatted the drive: clean it before showing it. It can be empty.
    pub label: String,
    pub kind: DriveKind,
    /// The bytes that the user may still write.
    pub free: u64,
    pub total: u64,
}

/// The drives that can be taken away and that can be read now. A sleeping disk can take seconds to
/// answer: call it from a worker thread.
#[must_use]
pub fn plugged() -> Vec<Drive> {
    // SAFETY: only changes how this thread hears of an empty reader: by an error, not by a question.
    let _changed = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    letters().filter_map(read).collect()
}

fn letters() -> impl Iterator<Item = DriveLetter> {
    // SAFETY: takes no argument.
    letters_in(unsafe { GetLogicalDrives() })
}

/// The lowest bit stands for A.
fn letters_in(mask: u32) -> impl Iterator<Item = DriveLetter> {
    let has = move |&(place, _): &(usize, char)| (mask >> place) & 1 == 1;
    ('A'..='Z')
        .enumerate()
        .filter(has)
        .map(|(_, letter)| DriveLetter(letter))
}

/// `None` for a drive that stays in the PC, for an empty reader and for a locked disk.
fn read(letter: DriveLetter) -> Option<Drive> {
    let kind = kind_of(letter)?;
    let label = label_of(letter).ok()?;
    let (free, total) = space_of(letter).ok()?;
    Some(Drive {
        letter,
        label,
        kind,
        free,
        total,
    })
}

fn kind_of(letter: DriveLetter) -> Option<DriveKind> {
    if windows_folder().is_none_or(|folder| folder.starts_with(letter.root())) {
        return None;
    }
    // SAFETY: the name is null-terminated and outlives the call.
    match unsafe { GetDriveTypeW(&letter.root_name()) } {
        DRIVE_REMOVABLE => Some(DriveKind::Removable),
        DRIVE_FIXED => {
            let bus = device::bus_of(letter).ok()?;
            [BusTypeUsb, BusType1394]
                .contains(&bus)
                .then_some(DriveKind::Disk)
        }
        _ => None,
    }
}

fn label_of(letter: DriveLetter) -> Result<String> {
    let mut label = [0_u16; LABEL_CAPACITY];
    let root = letter.root_name();
    // SAFETY: the name is null-terminated, and the buffer outlives the call, which receives its length.
    unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) }?;
    Ok(text_until_zero(&label))
}

fn space_of(letter: DriveLetter) -> Result<(u64, u64)> {
    let (mut free, mut total) = (0, 0);
    let root = letter.root_name();
    // SAFETY: the name is null-terminated and both numbers outlive the call.
    unsafe { GetDiskFreeSpaceExW(&root, Some(&raw mut free), Some(&raw mut total), None) }?;
    Ok((free, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bit_is_a_letter() {
        let found: Vec<String> = letters_in(0b1_0100)
            .map(|letter| letter.to_string())
            .collect();
        assert_eq!(found, ["C:", "E:"]);
        assert_eq!(letters_in(0).count(), 0);
        assert_eq!(DriveLetter('E').root(), PathBuf::from(r"E:\"));
    }

    #[test]
    fn the_drive_of_windows_is_never_offered() {
        let of_windows = letters().filter(|letter| {
            windows_folder().is_some_and(|folder| folder.starts_with(letter.root()))
        });
        let kinds: Vec<Option<DriveKind>> = of_windows.map(kind_of).collect();
        assert_eq!(kinds, [None]);
    }
}
