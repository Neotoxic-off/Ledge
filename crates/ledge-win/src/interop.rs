//! Conversions shared by the modules that call Windows.

use std::{
    ffi::c_void,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::OnceLock,
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
            Threading::CreateEventW,
        },
    },
    core::{GUID, Interface, PWSTR, init_mta},
};

use crate::{Error, Result};

/// Who puts an event back to rest.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventReset {
    /// The next operation.
    Manual,
    /// The wait that it ended.
    Automatic,
}

pub(crate) fn event(reset: EventReset) -> Result<OwnedHandle> {
    let is_manual = reset == EventReset::Manual;
    // SAFETY: no name and no attributes are passed.
    let event = unsafe { CreateEventW(None, is_manual, false, None) }?;
    // SAFETY: the event was just created and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(event.0) })
}

pub(crate) fn raw(owner: &impl AsRawHandle) -> HANDLE {
    HANDLE(owner.as_raw_handle())
}

/// The size of a structure, in the type Windows expects.
pub(crate) fn struct_size<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(0)
}

/// The error left by the Windows call that just failed on this thread.
pub(crate) fn last_error() -> Error {
    windows::core::Error::from_thread().into()
}

/// The text of a fixed buffer, up to its terminating zero.
pub(crate) fn text_until_zero(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

/// Copies a string that Windows allocated for the caller, then frees it.
pub(crate) fn take_string(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: a non-null string returned by COM is null-terminated.
    let units = unsafe { text.as_wide() };
    let copy = String::from_utf16_lossy(units);
    // SAFETY: the string was allocated by COM for us and is not used afterwards.
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast::<c_void>())) };
    copy
}

/// Makes COM usable on every thread. A thread with its own apartment keeps it.
pub(crate) fn ensure_com() -> Result<()> {
    static STARTED: OnceLock<windows::core::Result<()>> = OnceLock::new();
    Ok(STARTED.get_or_init(init_mta).clone()?)
}

/// Creates a COM object.
pub(crate) fn create_object<T: Interface>(class: &GUID) -> Result<T> {
    ensure_com()?;
    // SAFETY: COM is started, and `T` checks the interface it receives.
    Ok(unsafe { CoCreateInstance(&raw const *class, None, CLSCTX_ALL) }?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stops_at_the_first_zero_or_at_the_end() {
        assert_eq!(text_until_zero(&[72, 105, 0, 33]), "Hi");
        assert_eq!(text_until_zero(&[72, 105]), "Hi");
        assert_eq!(text_until_zero(&[]), "");
    }
}
