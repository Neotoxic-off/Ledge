//! Hides the Windows taskbar, and gives it back exactly as the user had it.

use std::{fs, io::ErrorKind, path::Path};

use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::{
            Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage},
            WindowsAndMessaging::{
                FindWindowExW, GetClassNameW, GetShellWindow, GetWindowThreadProcessId,
                IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{Error, Result};

const PRIMARY_CLASS: PCWSTR = w!("Shell_TrayWnd");
const SECONDARY_CLASS: PCWSTR = w!("Shell_SecondaryTrayWnd");
const CLASS_NAME_CAPACITY: usize = 64;

/// The user's taskbar settings, saved on disk before Ledge changes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct SavedState {
    app_bar_flags: u32,
}

/// Hides every taskbar. The first call saves the user's settings in `journal`.
///
/// # Errors
/// Fails when Explorer has no taskbar yet or when the journal cannot be written.
pub fn hide(journal: &Path) -> Result<()> {
    let primary = primary().ok_or(Error::TaskbarNotFound)?;
    // A journal left by a crash holds the real settings: never overwrite it.
    if read_journal(journal)?.is_none() {
        let saved = SavedState {
            app_bar_flags: app_bar_flags(primary),
        };
        write_journal(journal, saved)?;
    }
    // Auto-hide frees the work area. Setting it again would make Explorer show the bar.
    if app_bar_flags(primary) & ABS_AUTOHIDE == 0 {
        set_app_bar_flags(primary, ABS_AUTOHIDE);
    }
    for window in all() {
        conceal(window);
    }
    Ok(())
}

/// Shows every taskbar with the settings saved in `journal`, then deletes it.
/// Does nothing when there is no journal.
///
/// # Errors
/// Fails, and keeps the journal, when Explorer has no taskbar or the journal is unreadable.
pub fn restore(journal: &Path) -> Result<()> {
    let Some(saved) = read_journal(journal)? else {
        return Ok(());
    };
    let primary = primary().ok_or(Error::TaskbarNotFound)?;
    set_app_bar_flags(primary, saved.app_bar_flags);
    for window in all() {
        // SAFETY: ShowWindow accepts any handle; a stale one only makes the call a no-op.
        let _was_visible = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    }
    match fs::remove_file(journal) {
        Err(source) if source.kind() != ErrorKind::NotFound => Err(journal_error(journal, source)),
        _ => Ok(()),
    }
}

/// True when at least one taskbar window is shown.
#[must_use]
pub fn is_visible() -> bool {
    all().into_iter().any(|window| {
        // SAFETY: IsWindowVisible accepts any handle and only reads.
        unsafe { IsWindowVisible(window) }.as_bool()
    })
}

pub(crate) fn primary() -> Option<HWND> {
    explorer_windows(PRIMARY_CLASS).into_iter().next()
}

/// The process that owns the desktop, or `None` while Explorer is not running.
pub(crate) fn explorer_process() -> Option<u32> {
    // SAFETY: takes no argument and only reads.
    let desktop = unsafe { GetShellWindow() };
    (!desktop.is_invalid()).then(|| process_of(desktop))
}

pub(crate) fn conceal(window: HWND) {
    // SAFETY: ShowWindow accepts any handle; a stale one only makes the call a no-op.
    let _was_visible = unsafe { ShowWindow(window, SW_HIDE) };
}

pub(crate) fn is_taskbar(window: HWND) -> bool {
    let mut buffer = [0_u16; CLASS_NAME_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    let name = String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)]);
    name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}

fn all() -> Vec<HWND> {
    let mut windows = explorer_windows(PRIMARY_CLASS);
    windows.extend(explorer_windows(SECONDARY_CLASS));
    windows
}

/// Other programs create windows with these classes to read the tray, so the owner is checked.
fn explorer_windows(class: PCWSTR) -> Vec<HWND> {
    let Some(explorer) = explorer_process() else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    let mut previous = None;
    while let Some(window) = next_window(previous, class) {
        if process_of(window) == explorer {
            windows.push(window);
        }
        previous = Some(window);
    }
    windows
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0_u32;
    // SAFETY: `process` outlives the call; a stale window leaves it at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    process
}

fn next_window(after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    // SAFETY: `class` is a static null-terminated string; a stale `after` makes the call fail.
    unsafe { FindWindowExW(None, after, class, None) }.ok()
}

fn app_bar_data(taskbar: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: u32::try_from(size_of::<APPBARDATA>()).unwrap_or(0),
        hWnd: taskbar,
        ..Default::default()
    }
}

fn app_bar_flags(taskbar: HWND) -> u32 {
    let mut request = app_bar_data(taskbar);
    // SAFETY: `request` is a valid APPBARDATA with its size set.
    let flags = unsafe { SHAppBarMessage(ABM_GETSTATE, &raw mut request) };
    u32::try_from(flags).unwrap_or(0)
}

fn set_app_bar_flags(taskbar: HWND, flags: u32) {
    let mut request = app_bar_data(taskbar);
    request.lParam = LPARAM(isize::try_from(flags).unwrap_or(0));
    // SAFETY: `request` is a valid APPBARDATA with its size set.
    // ABM_SETSTATE always returns TRUE, so there is no result to check.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &raw mut request) };
}

fn read_journal(path: &Path) -> Result<Option<SavedState>> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(source) if source.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(journal_error(path, source)),
    };
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|source| Error::JournalFormat {
            path: path.to_owned(),
            source,
        })
}

fn write_journal(path: &Path, state: SavedState) -> Result<()> {
    let text = serde_json::to_vec(&state).map_err(|source| Error::JournalFormat {
        path: path.to_owned(),
        source,
    })?;
    // Rename is atomic: a crash never leaves half a journal.
    let partial = path.with_extension("part");
    fs::write(&partial, text)
        .and_then(|()| fs::rename(&partial, path))
        .map_err(|source| journal_error(path, source))
}

fn journal_error(path: &Path, source: std::io::Error) -> Error {
    Error::Journal {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn journal_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ledge-{name}-{}.json", std::process::id()))
    }

    #[test]
    fn journal_round_trip_returns_saved_state() -> TestResult {
        let path = journal_path("round-trip");
        let state = SavedState { app_bar_flags: 1 };
        write_journal(&path, state)?;
        assert_eq!(read_journal(&path)?, Some(state));
        fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn missing_journal_reads_as_none() -> TestResult {
        assert_eq!(read_journal(&journal_path("missing"))?, None);
        Ok(())
    }

    #[test]
    fn damaged_journal_is_reported_and_kept() -> TestResult {
        let path = journal_path("damaged");
        fs::write(&path, "{")?;
        assert!(matches!(restore(&path), Err(Error::JournalFormat { .. })));
        assert!(path.exists());
        fs::remove_file(path)?;
        Ok(())
    }
}
