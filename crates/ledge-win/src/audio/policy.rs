//! Chooses the default sound device.
//!
//! Windows has no public call for that. `IPolicyConfig` is the interface its own sound page has used
//! since Windows 7, declared here by hand: only the one method Ledge calls is described.

use std::ffi::c_void;

use windows::{
    Win32::Media::Audio::{ERole, eCommunications, eConsole, eMultimedia},
    core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR},
};

use super::AudioDeviceId;
use crate::{Error, Result, interop::create_object};

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
/// The methods declared before `SetDefaultEndpoint`.
const METHODS_BEFORE: usize = 10;
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

#[repr(transparent)]
#[derive(Clone)]
struct PolicyConfig(IUnknown);

#[repr(C)]
struct PolicyConfigVtbl {
    base: IUnknown_Vtbl,
    unused: [usize; METHODS_BEFORE],
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

// SAFETY: a transparent wrapper of `IUnknown`, with the identifier and the method order of the
// interface.
unsafe impl Interface for PolicyConfig {
    type Vtable = PolicyConfigVtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

/// Makes Windows play or record with this device, for every kind of sound.
///
/// # Errors
/// Fails when the device is gone, or when this version of Windows no longer has the interface.
pub fn set_default_device(device: &AudioDeviceId) -> Result<()> {
    let policy: PolicyConfig =
        create_object(&POLICY_CONFIG_CLIENT).map_err(|error| match error {
            Error::Windows(source) => Error::DeviceChoiceUnsupported(source),
            other => other,
        })?;
    let id = HSTRING::from(device.0.as_str());
    let set = policy.vtable().set_default_endpoint;
    for role in ROLES {
        // SAFETY: the interface is live; the id is null-terminated and outlives the call.
        unsafe { set(policy.as_raw(), PCWSTR(id.as_ptr()), role) }.ok()?;
    }
    Ok(())
}
