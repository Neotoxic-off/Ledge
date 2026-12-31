//! The power mode that the user chooses. Windows keeps one for mains power and one for the battery.
//!
//! The calls are documented, but the first versions of Windows 11 lack them. They are looked up when
//! they are needed, so that Ledge starts there too.

use windows::{
    Win32::{
        Foundation::{FARPROC, WIN32_ERROR},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{GUID, Owned, PCSTR, s, w},
};

use super::{PowerSource, source, status};
use crate::{Error, Result};

/// The calls that read and those that write take a pointer to the mode.
type ModeCall = unsafe extern "system" fn(*mut GUID) -> u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerChoice {
    BestEfficiency,
    Balanced,
    BestPerformance,
}

impl PowerChoice {
    pub const ALL: [Self; 3] = [Self::BestEfficiency, Self::Balanced, Self::BestPerformance];

    /// The next one, in a circle.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::BestEfficiency => Self::Balanced,
            Self::Balanced => Self::BestPerformance,
            Self::BestPerformance => Self::BestEfficiency,
        }
    }

    const fn id(self) -> GUID {
        match self {
            Self::BestEfficiency => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
            Self::Balanced => GUID::zeroed(),
            Self::BestPerformance => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
        }
    }

    fn from_id(id: GUID) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.id() == id)
    }
}

/// What the user chose for the current source of power.
///
/// # Errors
/// Fails when this version of Windows lacks the call, or uses a mode of its own.
pub fn choice() -> Result<PowerChoice> {
    let name = match source(status()?) {
        PowerSource::Mains => s!("PowerGetUserConfiguredACPowerMode"),
        PowerSource::Battery => s!("PowerGetUserConfiguredDCPowerMode"),
    };
    let mut id = GUID::zeroed();
    call(name, &mut id)?;
    PowerChoice::from_id(id).ok_or(Error::PowerModeUnknown)
}

/// Chooses a mode for the current source of power, like the settings of Windows.
///
/// # Errors
/// Fails when this version of Windows lacks the call, or refuses the mode.
pub fn choose(choice: PowerChoice) -> Result<()> {
    let name = match source(status()?) {
        PowerSource::Mains => s!("PowerSetUserConfiguredACPowerMode"),
        PowerSource::Battery => s!("PowerSetUserConfiguredDCPowerMode"),
    };
    call(name, &mut choice.id())
}

/// `name` must be one of the four calls above.
fn call(name: PCSTR, id: &mut GUID) -> Result<()> {
    // SAFETY: the name is a static null-terminated string, searched in the folder of Windows only.
    let module = unsafe { LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }?;
    // SAFETY: the module was just loaded and nothing else frees this reference.
    let module = unsafe { Owned::new(module) };
    // SAFETY: the module is loaded and the name is null-terminated.
    let address = unsafe { GetProcAddress(*module, name) };
    // SAFETY: both are optional function pointers, and the four calls have this signature.
    let found = unsafe { std::mem::transmute::<FARPROC, Option<ModeCall>>(address) };
    let run = found.ok_or(Error::PowerCallMissing)?;
    // SAFETY: the module is still loaded, and `id` outlives the call.
    let outcome = unsafe { run(&raw mut *id) };
    Ok(WIN32_ERROR(outcome).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_is_reached_and_recognised() {
        let mut choice = PowerChoice::Balanced;
        for _ in PowerChoice::ALL {
            assert_eq!(PowerChoice::from_id(choice.id()), Some(choice));
            choice = choice.next();
        }
        assert_eq!(choice, PowerChoice::Balanced);
        assert_eq!(PowerChoice::from_id(GUID::from_u128(1)), None);
    }
}
