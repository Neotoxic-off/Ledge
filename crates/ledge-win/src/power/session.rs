//! Locks, suspends or ends the session. Windows lets the open programs ask to save first.

use windows::Win32::{
    Foundation::{ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID},
    Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
        SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_PRIVILEGES_ATTRIBUTES,
        TOKEN_QUERY,
    },
    System::{
        Power::SetSuspendState,
        Shutdown::{
            EWX_HYBRID_SHUTDOWN, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN,
            EXIT_WINDOWS_FLAGS, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED,
        },
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};
use windows::core::{Owned, PCWSTR};

use crate::{Error, Result, interop::last_error};

/// Shows the lock screen.
///
/// # Errors
/// Fails when an administrator turned it off.
pub fn lock() -> Result<()> {
    // SAFETY: takes no argument.
    Ok(unsafe { LockWorkStation() }?)
}

/// Puts the PC to sleep. It returns once the PC is awake again: call it from a worker thread.
///
/// # Errors
/// Fails when the PC cannot sleep.
pub fn sleep() -> Result<()> {
    let _right = ShutdownRight::take()?;
    // SAFETY: takes no pointer.
    if unsafe { SetSuspendState(0, 0, 0) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// # Errors
/// Fails when Windows refuses to end the session.
pub fn sign_out() -> Result<()> {
    leave(EWX_LOGOFF)
}

/// # Errors
/// Fails when the user may not restart this PC.
pub fn restart() -> Result<()> {
    let _right = ShutdownRight::take()?;
    leave(EWX_REBOOT)
}

/// # Errors
/// Fails when the user may not shut this PC down.
pub fn shut_down() -> Result<()> {
    let _right = ShutdownRight::take()?;
    // The hybrid way is the one of Windows: it keeps the fast startup that the user chose.
    leave(EWX_SHUTDOWN | EWX_POWEROFF | EWX_HYBRID_SHUTDOWN)
}

fn leave(how: EXIT_WINDOWS_FLAGS) -> Result<()> {
    // SAFETY: takes no pointer.
    Ok(unsafe { ExitWindowsEx(how, SHTDN_REASON_FLAG_PLANNED) }?)
}

/// The privilege to turn off the PC, given back on drop.
struct ShutdownRight {
    token: Owned<HANDLE>,
    privilege: LUID,
}

impl ShutdownRight {
    fn take() -> Result<Self> {
        let mut token = HANDLE::default();
        let access = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
        // SAFETY: takes no argument; the pseudo handle needs no closing.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: `token` outlives the call, which only writes to it.
        unsafe { OpenProcessToken(process, access, &raw mut token) }?;
        // SAFETY: the token was just opened and nothing else owns it.
        let token = unsafe { Owned::new(token) };
        let mut privilege = LUID::default();
        // SAFETY: the name is static and `privilege` outlives the call.
        unsafe { LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &raw mut privilege) }?;
        let right = Self { token, privilege };
        right.set(SE_PRIVILEGE_ENABLED)?;
        Ok(right)
    }

    fn set(&self, attributes: TOKEN_PRIVILEGES_ATTRIBUTES) -> Result<()> {
        let request = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: self.privilege,
                Attributes: attributes,
            }],
        };
        // SAFETY: `request` holds the one privilege it announces and outlives the call.
        unsafe {
            AdjustTokenPrivileges(*self.token, false, Some(&raw const request), 0, None, None)
        }?;
        // The call succeeds even when the user does not have the privilege.
        let outcome = windows::core::Error::from_thread().code();
        if outcome == ERROR_NOT_ALL_ASSIGNED.to_hresult() {
            return Err(Error::ShutdownRefused);
        }
        Ok(())
    }
}

impl Drop for ShutdownRight {
    fn drop(&mut self) {
        if let Err(error) = self.set(TOKEN_PRIVILEGES_ATTRIBUTES(0)) {
            eprintln!("ledge: cannot give back the right to turn off the PC: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_to_shut_down_is_taken_and_given_back() -> Result<()> {
        let right = ShutdownRight::take()?;
        drop(right);
        Ok(())
    }
}
