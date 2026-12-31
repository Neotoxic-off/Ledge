//! Lets a drive go without losing anything: Windows first agrees that nobody uses it.

use std::{fs::File, thread, time::Duration};

use windows::Win32::{
    Devices::DeviceAndDriverInstallation::{
        CM_Request_Device_EjectW, CR_REMOVE_VETOED, PNP_VETO_TYPE, PNP_VetoIllegalDeviceRequest,
        PNP_VetoInsufficientRights, PNP_VetoNonDisableable,
    },
    Foundation::{GENERIC_READ, GENERIC_WRITE, MAX_PATH},
    System::Ioctl::{
        FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA,
        IOCTL_STORAGE_MEDIA_REMOVAL, PREVENT_MEDIA_REMOVAL,
    },
};

use super::{
    DriveKind, DriveLetter,
    device::{DeviceNumber, ask, carrier_of, check, number_of, open_volume},
    kind_of, letters, read,
};
use crate::{Error, Result};

/// A program that only looked at the drive, such as an antivirus, lets it go within a moment.
const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_millis(200);
const VETO_CAPACITY: usize = MAX_PATH as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ejection {
    /// The user can take the drive away.
    Done,
    /// A file of it is open. Nothing was changed.
    InUse,
}

/// Writes what is still to be written and lets the whole device go. It never closes the files of
/// another program. It can take seconds: call it from a worker thread.
///
/// # Errors
/// Fails when the drive is gone or stays in the PC, and when Windows refuses for another reason than an
/// open file.
pub fn eject(letter: DriveLetter) -> Result<Ejection> {
    let kind = kind_of(letter).ok_or(Error::DriveGone)?;
    let number = number_of(letter)?;
    if kind == DriveKind::Removable {
        let outcome = eject_media(number)?;
        // Some sticks accept the request and stay there: the device itself must then go.
        if outcome == Ejection::InUse || read(letter).is_none() {
            return Ok(outcome);
        }
    }
    unplug(number)
}

/// Every volume of the device is locked before the first one is dismounted. The locks end with the files.
// shortcut: a volume without a letter is not locked, list the volumes by name when sticks with one are met.
fn eject_media(number: DeviceNumber) -> Result<Ejection> {
    let is_beside = |other: &DriveLetter| number_of(*other).is_ok_and(|found| found == number);
    let mut volumes = Vec::new();
    for neighbour in letters().filter(is_beside) {
        let volume = open_volume(neighbour, GENERIC_READ.0 | GENERIC_WRITE.0)?;
        if !lock(&volume) {
            return Ok(Ejection::InUse);
        }
        volumes.push(volume);
    }
    for volume in &volumes {
        ask::<(), ()>(volume, FSCTL_DISMOUNT_VOLUME, &())?;
    }
    // Windows opens a locked volume to nobody else, so the request goes through one of the locks.
    let device = volumes.first().ok_or(Error::DriveGone)?;
    let allow = PREVENT_MEDIA_REMOVAL {
        PreventMediaRemoval: 0,
    };
    // A device that cannot hold its media refuses this, and needs it no more.
    let _allowed = ask::<_, ()>(device, IOCTL_STORAGE_MEDIA_REMOVAL, &allow);
    ask::<(), ()>(device, IOCTL_STORAGE_EJECT_MEDIA, &())?;
    Ok(Ejection::Done)
}

fn lock(volume: &File) -> bool {
    patiently(|| ask::<(), ()>(volume, FSCTL_LOCK_VOLUME, &()).is_ok())
}

/// Asks every program and driver, like "Safely remove hardware": one that uses the device says no.
fn unplug(number: DeviceNumber) -> Result<Ejection> {
    let carrier = carrier_of(number)?;
    let mut outcome = Ok(Ejection::InUse);
    patiently(|| {
        let mut veto = PNP_VETO_TYPE::default();
        // With a place for the name of who refuses, Windows shows no window of its own.
        let mut name = [0_u16; VETO_CAPACITY];
        // SAFETY: `veto` and the buffer, whose length is given, outlive the call.
        let answer =
            unsafe { CM_Request_Device_EjectW(carrier.0, Some(&raw mut veto), Some(&mut name), 0) };
        outcome = if answer == CR_REMOVE_VETOED && is_about_use(veto) {
            Ok(Ejection::InUse)
        } else {
            check(answer).map(|()| Ejection::Done)
        };
        !matches!(outcome, Ok(Ejection::InUse))
    });
    outcome
}

/// Whether closing files could change the answer.
fn is_about_use(veto: PNP_VETO_TYPE) -> bool {
    ![
        PNP_VetoIllegalDeviceRequest,
        PNP_VetoInsufficientRights,
        PNP_VetoNonDisableable,
    ]
    .contains(&veto)
}

/// Tries again for a moment, until it works. Returns false when it never did.
fn patiently(mut attempt: impl FnMut() -> bool) -> bool {
    (0..TRIES).any(|index| {
        if index > 0 {
            thread::sleep(PAUSE);
        }
        attempt()
    })
}

#[cfg(test)]
mod tests {
    use windows::Win32::Devices::DeviceAndDriverInstallation::PNP_VetoOutstandingOpen;

    use super::*;

    #[test]
    fn only_an_open_file_asks_for_patience() {
        assert!(is_about_use(PNP_VetoOutstandingOpen));
        assert!(!is_about_use(PNP_VetoInsufficientRights));
    }

    #[test]
    fn an_attempt_is_made_again_until_it_works() {
        let mut attempts = 0;
        let works = patiently(|| {
            attempts += 1;
            attempts == 2
        });
        assert_eq!((works, attempts), (true, 2));
    }
}
