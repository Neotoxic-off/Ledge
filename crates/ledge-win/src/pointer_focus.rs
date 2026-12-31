//! The window under the pointer takes the keyboard, without coming to the front.
//!
//! Windows does it itself, once it is asked to. The change is not written in the profile of the user,
//! so it never outlives the session.

use std::{ffi::c_void, path::Path, ptr, time::Duration};

use serde::{Deserialize, Serialize};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETACTIVEWINDOWTRACKING, SPI_GETACTIVEWNDTRKTIMEOUT, SPI_GETACTIVEWNDTRKZORDER,
    SPI_SETACTIVEWINDOWTRACKING, SPI_SETACTIVEWNDTRKTIMEOUT, SPI_SETACTIVEWNDTRKZORDER,
    SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

use crate::{Result, journal};

pub const JOURNAL_FILE: &str = "pointer-focus.json";

/// Each number as Windows gives it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Former {
    tracking: u32,
    raising: u32,
    delay: u32,
}

/// Turns it on. What the user had is saved in `journal` first.
///
/// # Errors
/// Fails when Windows refuses, or when the journal cannot be written.
pub fn start(journal: &Path, delay: Duration) -> Result<()> {
    // A journal left by a crash holds the real settings: never overwrite it.
    if journal::read::<Former>(journal)?.is_none() {
        let former = Former {
            tracking: read(SPI_GETACTIVEWINDOWTRACKING)?,
            raising: read(SPI_GETACTIVEWNDTRKZORDER)?,
            delay: read(SPI_GETACTIVEWNDTRKTIMEOUT)?,
        };
        journal::write(journal, &former)?;
    }
    let delay = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX);
    write(SPI_SETACTIVEWNDTRKTIMEOUT, delay)?;
    write(SPI_SETACTIVEWNDTRKZORDER, 0)?;
    resume()
}

/// Stops for a while, for example while a panel has the keyboard.
///
/// # Errors
/// Fails when Windows refuses.
pub fn pause() -> Result<()> {
    write(SPI_SETACTIVEWINDOWTRACKING, 0)
}

/// Goes on after [`pause`].
///
/// # Errors
/// Fails when Windows refuses.
pub fn resume() -> Result<()> {
    write(SPI_SETACTIVEWINDOWTRACKING, 1)
}

/// Gives the user their own settings back. Does nothing without a journal.
///
/// # Errors
/// Fails, and keeps the journal, when Windows refuses.
pub fn give_back(journal: &Path) -> Result<()> {
    let Some(former) = journal::read::<Former>(journal)? else {
        return Ok(());
    };
    write(SPI_SETACTIVEWINDOWTRACKING, former.tracking)?;
    write(SPI_SETACTIVEWNDTRKZORDER, former.raising)?;
    write(SPI_SETACTIVEWNDTRKTIMEOUT, former.delay)?;
    journal::delete(journal)
}

fn read(action: SYSTEM_PARAMETERS_INFO_ACTION) -> Result<u32> {
    let mut value = 0_u32;
    let destination = (&raw mut value).cast::<c_void>();
    // SAFETY: each of these actions writes one 32-bit number to `value`, which outlives the call.
    unsafe {
        SystemParametersInfoW(
            action,
            0,
            Some(destination),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
    }?;
    Ok(value)
}

fn write(action: SYSTEM_PARAMETERS_INFO_ACTION, value: u32) -> Result<()> {
    // These actions take the number itself in place of a pointer.
    let number = usize::try_from(value).unwrap_or(0);
    let argument = ptr::without_provenance_mut::<c_void>(number);
    // SAFETY: Windows does not follow the argument of these actions.
    unsafe {
        SystemParametersInfoW(
            action,
            0,
            Some(argument),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
    }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_user_can_be_read() -> Result<()> {
        assert!(read(SPI_GETACTIVEWINDOWTRACKING)? <= 1);
        assert!(read(SPI_GETACTIVEWNDTRKZORDER)? <= 1);
        read(SPI_GETACTIVEWNDTRKTIMEOUT)?;
        Ok(())
    }
}
