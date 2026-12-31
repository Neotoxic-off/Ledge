//! What Ledge needs to know about a running process.

use std::{ffi::c_void, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, FILETIME, HANDLE},
        Security::{
            GetTokenInformation, TOKEN_ELEVATION, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
            TOKEN_STATISTICS, TokenElevation, TokenStatistics,
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            ProcessStatus::{
                K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
            },
            SystemInformation::GetWindowsDirectoryW,
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
                QueryFullProcessImageNameW, TerminateProcess,
            },
        },
    },
    core::{Owned, PWSTR},
};

use crate::{
    Result,
    apps::AppId,
    interop::{struct_size, text_until_zero},
    load::ticks,
};

/// The longest path Windows can return, in UTF-16 units.
const PATH_CAPACITY: usize = 32_768;
/// Enough for the folder of Windows.
const FOLDER_CAPACITY: usize = 260;
/// `APPLICATION_USER_MODEL_ID_MAX_LENGTH`, with its terminating zero.
const APP_ID_CAPACITY: usize = 130;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessId(pub u32);

/// Whether a process runs as administrator. Ledge cannot control an elevated window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Standard,
    Elevated,
}

/// Ends a process that does not answer any more, without asking it.
///
/// # Errors
/// Fails when the process is gone or belongs to someone else.
pub fn end(id: ProcessId) -> Result<()> {
    // SAFETY: takes no pointer; a stale id makes the call fail.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, false, id.0) }?;
    // SAFETY: the handle was just opened and nothing else owns it.
    let process = unsafe { Owned::new(handle) };
    // SAFETY: the handle is live and was opened with the right to end the process.
    Ok(unsafe { TerminateProcess(*process, 1) }?)
}

/// A process opened with the least rights that allow reading its identity.
pub(crate) struct Process(Owned<HANDLE>);

impl Process {
    pub(crate) fn open(id: ProcessId) -> Result<Self> {
        // SAFETY: takes no pointer; a stale id makes the call fail.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id.0) }?;
        // SAFETY: the handle was just opened and nothing else owns it.
        Ok(Self(unsafe { Owned::new(handle) }))
    }

    pub(crate) fn path(&self) -> Option<PathBuf> {
        let mut buffer = vec![0_u16; PATH_CAPACITY];
        let mut length = u32::try_from(buffer.len()).ok()?;
        // SAFETY: the buffer outlives the call, which receives its length.
        unsafe {
            QueryFullProcessImageNameW(
                *self.0,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &raw mut length,
            )
        }
        .ok()?;
        Some(PathBuf::from(text_until_zero(&buffer)))
    }

    /// The application id of a packaged app, or `None` for a classic program.
    pub(crate) fn app_id(&self) -> Option<AppId> {
        let mut buffer = [0_u16; APP_ID_CAPACITY];
        let mut length = u32::try_from(buffer.len()).ok()?;
        // SAFETY: the buffer outlives the call, which receives its length.
        let status = unsafe {
            GetApplicationUserModelId(*self.0, &raw mut length, Some(PWSTR(buffer.as_mut_ptr())))
        };
        (status == ERROR_SUCCESS).then(|| AppId(text_until_zero(&buffer)))
    }

    /// The time that the processors spent on it, in units of 100 nanoseconds.
    pub(crate) fn time(&self) -> Option<u64> {
        let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: the handle is live and the four times outlive the call.
        unsafe {
            GetProcessTimes(
                *self.0,
                &raw mut created,
                &raw mut ended,
                &raw mut kernel,
                &raw mut user,
            )
        }
        .ok()?;
        Some(ticks(kernel).saturating_add(ticks(user)))
    }

    /// The memory that it does not share with others, in bytes.
    pub(crate) fn memory(&self) -> Option<u64> {
        let size = struct_size::<PROCESS_MEMORY_COUNTERS_EX2>();
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: size,
            ..PROCESS_MEMORY_COUNTERS_EX2::default()
        };
        let destination = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
        // SAFETY: the handle is live; the structure knows its size, starts like the one that is
        // expected and outlives the call.
        unsafe { K32GetProcessMemoryInfo(*self.0, destination, size) }
            .ok()
            .ok()?;
        u64::try_from(counters.PrivateWorkingSetSize).ok()
    }

    pub(crate) fn elevation(&self) -> Result<Elevation> {
        let mut token = HANDLE::default();
        // SAFETY: `token` outlives the call, which only writes to it.
        let opened = unsafe { OpenProcessToken(*self.0, TOKEN_QUERY, &raw mut token) };
        match opened {
            // Windows keeps the token of an elevated process from a standard one.
            Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                return Ok(Elevation::Elevated);
            }
            other => other?,
        }
        // SAFETY: the token was just opened and nothing else owns it.
        let owned_token = unsafe { Owned::new(token) };
        let mut elevation = TOKEN_ELEVATION::default();
        let destination = (&raw mut elevation).cast::<c_void>();
        read_token(
            *owned_token,
            TokenElevation,
            destination,
            struct_size::<TOKEN_ELEVATION>(),
        )?;
        Ok(match elevation.TokenIsElevated {
            0 => Elevation::Standard,
            _ => Elevation::Elevated,
        })
    }
}

/// The folder of Windows, such as `C:\Windows`.
pub(crate) fn windows_folder() -> Option<PathBuf> {
    let mut buffer = [0_u16; FOLDER_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    let length = unsafe { GetWindowsDirectoryW(Some(&mut buffer)) };
    let name = buffer.get(..usize::try_from(length).ok()?)?;
    (!name.is_empty()).then(|| PathBuf::from(String::from_utf16_lossy(name)))
}

/// Names one sign-in of the user: it changes each time they sign in, even after a fast startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInId(pub u64);

/// The sign-in that Ledge runs in.
///
/// # Errors
/// Fails when Windows does not let the process read its own identity.
pub fn sign_in() -> Result<SignInId> {
    let mut token = HANDLE::default();
    // SAFETY: takes no argument and returns a constant that needs no closing.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: `token` outlives the call, which only writes to it.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }?;
    // SAFETY: the token was just opened and nothing else owns it.
    let owned_token = unsafe { Owned::new(token) };
    let mut statistics = TOKEN_STATISTICS::default();
    let destination = (&raw mut statistics).cast::<c_void>();
    read_token(
        *owned_token,
        TokenStatistics,
        destination,
        struct_size::<TOKEN_STATISTICS>(),
    )?;
    let id = statistics.AuthenticationId;
    let high = u64::from(id.HighPart.cast_unsigned());
    Ok(SignInId(high << u32::BITS | u64::from(id.LowPart)))
}

/// `destination` must have the type of the class, whose size is given.
fn read_token(
    token: HANDLE,
    class: TOKEN_INFORMATION_CLASS,
    destination: *mut c_void,
    size: u32,
) -> Result<()> {
    let mut written = 0_u32;
    // SAFETY: both callers pass a local structure of the requested class with its own size.
    unsafe { GetTokenInformation(token, class, Some(destination), size, &raw mut written) }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_has_its_own_path_and_no_app_id() -> Result<()> {
        let process = Process::open(ProcessId(std::process::id()))?;
        assert_eq!(process.path(), std::env::current_exe().ok());
        assert_eq!(process.app_id(), None);
        process.elevation()?;
        Ok(())
    }

    #[test]
    fn the_sign_in_stays_the_same_while_the_program_runs() -> Result<()> {
        assert_eq!(sign_in()?, sign_in()?);
        Ok(())
    }
}
