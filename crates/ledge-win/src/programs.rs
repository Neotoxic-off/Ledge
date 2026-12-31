//! What the running programs take from the PC, and how to end one.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Storage::EnhancedStorage::PKEY_FileDescription,
        System::ProcessStatus::K32EnumProcesses,
        UI::Shell::{ExtractIconExW, IShellItem2, SHCreateItemFromParsingName},
    },
    core::HSTRING,
};

use crate::{
    Error, Result,
    interop::{ensure_com, take_string},
    process::{self, Process, ProcessId, windows_folder},
};

/// More processes than a PC runs. Those beyond are left out.
const CAPACITY: usize = 8192;

/// What one process took so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessUse {
    pub id: ProcessId,
    /// `None` for a process that Windows protects.
    pub program: Option<PathBuf>,
    /// The time that the processors spent on it, in units of 100 nanoseconds.
    pub time: u64,
    /// The memory that it alone uses, in bytes.
    pub memory: u64,
}

/// Every process that runs now.
///
/// # Errors
/// Fails when Windows does not list them.
pub fn running() -> Result<Vec<ProcessUse>> {
    Ok(process_ids()?.into_iter().map(read).collect())
}

/// The name that a program gives itself, such as "Google Chrome" for `chrome.exe`.
#[must_use]
pub fn description(program: &Path) -> Option<String> {
    ensure_com().ok()?;
    let name = HSTRING::from(program);
    // SAFETY: the name outlives the call.
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(&name, None) }.ok()?;
    // SAFETY: the item is live and the key is a constant.
    let text = unsafe { item.GetString(&PKEY_FileDescription) }.ok()?;
    let words = take_string(text);
    Some(words.trim().to_owned()).filter(|words| !words.is_empty())
}

/// Whether the file of a program holds a picture of its own.
#[must_use]
pub fn has_icon(program: &Path) -> bool {
    let name = HSTRING::from(program);
    // SAFETY: the name outlives the call, which only counts the icons: no handle is made.
    unsafe { ExtractIconExW(&name, -1, None, None, 0) > 0 }
}

/// Whether a program belongs to Windows itself, which may stop working without it.
#[must_use]
pub fn is_part_of_windows(program: &Path) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    // Without its folder, nothing proves that the program is safe to end.
    windows_folder().is_none_or(|folder| lower(program).starts_with(lower(&folder)))
}

/// Ends every process of a program without asking them: what they did not save is lost.
///
/// # Errors
/// Fails when the program belongs to Windows, or when one of its processes cannot be ended. The
/// others are ended all the same.
pub fn end(program: &Path) -> Result<()> {
    if is_part_of_windows(program) {
        return Err(Error::PartOfWindows(program.to_owned()));
    }
    let of_program = |id: &ProcessId| {
        let path = Process::open(*id).ok().and_then(|process| process.path());
        path.as_deref() == Some(program)
    };
    let mut outcome = Ok(());
    for id in process_ids()?.into_iter().filter(of_program) {
        // A process often ends with the one that started it.
        if let Err(error) = process::end(id)
            && Process::open(id).is_ok()
        {
            outcome = Err(error);
        }
    }
    outcome
}

fn process_ids() -> Result<Vec<ProcessId>> {
    let mut ids = vec![0_u32; CAPACITY];
    let size = u32::try_from(size_of_val(ids.as_slice())).unwrap_or(0);
    let mut written = 0_u32;
    // SAFETY: the list and the count outlive the call, which receives the size of the list.
    unsafe { K32EnumProcesses(ids.as_mut_ptr(), size, &raw mut written) }.ok()?;
    let count = usize::try_from(written).unwrap_or(0) / size_of::<u32>();
    ids.truncate(count);
    // The idle process is not one.
    Ok(ids
        .into_iter()
        .filter(|&id| id != 0)
        .map(ProcessId)
        .collect())
}

fn read(id: ProcessId) -> ProcessUse {
    let process = Process::open(id).ok();
    let process = process.as_ref();
    ProcessUse {
        id,
        program: process.and_then(Process::path),
        time: process.and_then(Process::time).unwrap_or(0),
        memory: process.and_then(Process::memory).unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        process::{Command, id},
    };

    use super::*;

    #[test]
    fn this_test_is_one_of_the_processes() -> Result<()> {
        let running = running()?;
        let own = running.iter().find(|one| one.id == ProcessId(id()));
        assert_eq!(
            own.and_then(|one| one.program.clone()),
            env::current_exe().ok()
        );
        assert!(own.is_some_and(|one| one.memory > 0));
        Ok(())
    }

    #[test]
    fn a_program_of_windows_has_a_name_and_is_never_ended() {
        let explorer = windows_folder()
            .map(|folder| folder.join("explorer.exe"))
            .unwrap_or_default();
        assert!(description(&explorer).is_some());
        assert!(is_part_of_windows(&explorer));
        assert!(end(&explorer).is_err());
        assert!(!is_part_of_windows(Path::new(r"C:\Windows Tools\a.exe")));
    }

    /// The copy of a harmless program has a path that nothing else on the PC can have.
    #[test]
    fn every_process_of_a_program_is_ended() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let ping = windows_folder().ok_or("no folder of Windows")?;
        let folder = env::temp_dir().join(format!("ledge-programs-{}", id()));
        fs::create_dir_all(&folder)?;
        let program = folder.join("waits.exe");
        fs::copy(ping.join(r"System32\PING.EXE"), &program)?;
        let start = || {
            Command::new(&program)
                .args(["-n", "60", "127.0.0.1"])
                .spawn()
        };
        let mut children = [start()?, start()?];
        let path = children
            .iter()
            .find_map(|child| Process::open(ProcessId(child.id())).ok()?.path())
            .ok_or("no path")?;
        end(&path)?;
        for child in &mut children {
            assert!(!child.wait()?.success());
        }
        fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
