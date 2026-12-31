//! Keeps a single Ledge running per session.

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
    },
    core::w,
};

use crate::Result;

/// Held for as long as this process is the running Ledge.
pub struct InstanceLock(HANDLE);

impl InstanceLock {
    /// Returns `None` when another Ledge already runs in this session.
    ///
    /// # Errors
    /// Fails when Windows cannot create the mutex.
    pub fn acquire() -> Result<Option<Self>> {
        // SAFETY: the name is a static null-terminated string.
        let handle = unsafe { CreateMutexW(None, false, w!("Local\\Ledge.Instance")) }?;
        // SAFETY: reads this thread's last error, set by the call above.
        let last_error = unsafe { GetLastError() };
        let lock = Self(handle);
        Ok((last_error != ERROR_ALREADY_EXISTS).then_some(lock))
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed only here.
        let _closed = unsafe { CloseHandle(self.0) };
    }
}
