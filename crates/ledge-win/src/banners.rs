//! Keeps the banners of Windows away while Ledge shows its own, and gives them back.
//!
//! Windows documents no way to do so. `IQuietHoursSettings` is the interface that its own "Do not
//! disturb" button has used since Windows 10: the notifications still reach the notification centre,
//! where Ledge reads them. Only the two methods that Ledge calls are described here.

use std::{ffi::c_void, path::Path};

use serde::{Deserialize, Serialize};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR};

use crate::{
    Error, Result,
    interop::{create_object, take_string},
    journal,
};

/// The file that holds what to give back, next to the journal of the taskbar.
pub const JOURNAL_FILE: &str = "restore-banners.json";

const QUIET_HOURS_SETTINGS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
/// Every banner is shown.
const UNRESTRICTED: &str = "Microsoft.QuietHoursProfile.Unrestricted";
/// The button of Windows sets `PriorityOnly`, never this one: a change by the user can be told from
/// one by Ledge. It also holds the banners of the "priority" apps, that Ledge shows too.
const ALARMS_ONLY: &str = "Microsoft.QuietHoursProfile.AlarmsOnly";

#[repr(transparent)]
#[derive(Clone)]
struct QuietHoursSettings(IUnknown);

#[repr(C)]
struct QuietHoursSettingsVtbl {
    base: IUnknown_Vtbl,
    selected_profile: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT,
    select_profile: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
}

// SAFETY: a transparent wrapper of `IUnknown`, with the identifier and the method order of the
// interface.
unsafe impl Interface for QuietHoursSettings {
    type Vtable = QuietHoursSettingsVtbl;
    const IID: GUID = GUID::from_u128(0x6bff4732_81ec_4ffb_ae67_b6c1bc29631f);
}

impl QuietHoursSettings {
    fn open() -> Result<Self> {
        create_object(&QUIET_HOURS_SETTINGS)
    }

    fn profile(&self) -> Result<String> {
        let mut profile = PWSTR::null();
        let get = self.vtable().selected_profile;
        // SAFETY: the interface is live and `profile` outlives the call.
        unsafe { get(self.as_raw(), &raw mut profile) }.ok()?;
        Ok(take_string(profile))
    }

    fn select(&self, profile: &str) -> Result<()> {
        let id = HSTRING::from(profile);
        let set = self.vtable().select_profile;
        // SAFETY: the interface is live; the id is null-terminated and outlives the call.
        unsafe { set(self.as_raw(), PCWSTR(id.as_ptr())) }.ok()?;
        Ok(())
    }
}

/// What the user had, saved on disk before Ledge changes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedProfile {
    profile: String,
}

impl Default for SavedProfile {
    fn default() -> Self {
        Self {
            profile: UNRESTRICTED.to_owned(),
        }
    }
}

/// Holds the banners of Windows, after saving the user's choice in `journal`. Changes nothing when
/// the user already asked Windows not to disturb. It waits: call it from a worker thread.
///
/// # Errors
/// Fails when this version of Windows does not have the interface, or does not obey.
pub fn hold(journal: &Path) -> Result<()> {
    let settings = QuietHoursSettings::open()?;
    let saved = SavedProfile {
        profile: settings.profile()?,
    };
    if saved.profile != UNRESTRICTED {
        return Ok(());
    }
    journal::write(journal, &saved)?;
    let held = settings
        .select(ALARMS_ONLY)
        .and_then(|()| settings.profile());
    if held.as_ref().is_ok_and(|profile| profile == ALARMS_ONLY) {
        return Ok(());
    }
    // Asked even if nothing seems to have changed: Windows may still be about to obey.
    settings.select(&saved.profile)?;
    journal::delete(journal)?;
    Err(held.err().unwrap_or(Error::BannersRefused))
}

/// Gives back the choice saved in `journal`, then deletes it. A choice that the user made since is
/// kept. Does nothing when there is no journal.
///
/// # Errors
/// Fails, and keeps the journal, when Windows does not answer.
pub fn give_back(journal: &Path) -> Result<()> {
    let Some(saved) = journal::read::<SavedProfile>(journal)? else {
        return Ok(());
    };
    let settings = QuietHoursSettings::open()?;
    if settings.profile()? == ALARMS_ONLY {
        settings.select(&saved.profile)?;
    }
    journal::delete(journal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_journal_gives_the_banners_back() {
        assert_eq!(SavedProfile::default().profile, UNRESTRICTED);
    }

    #[test]
    fn without_a_journal_nothing_changes() {
        let missing = std::env::temp_dir().join("ledge-no-banners.json");
        assert!(give_back(&missing).is_ok());
    }
}
