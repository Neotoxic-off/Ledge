//! Hides the Windows taskbar, and gives it back exactly as the user had it.
//!
//! A taskbar that a new version of Windows keeps showing is made transparent, and lets the clicks through.

use std::path::Path;

use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM},
        UI::{
            Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage},
            WindowsAndMessaging::{
                FindWindowExW, GWL_EXSTYLE, GetClassNameW, GetLayeredWindowAttributes, GetPropW,
                GetShellWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible,
                LWA_ALPHA, SW_HIDE, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes,
                SetWindowLongPtrW, ShowWindow, WS_EX_LAYERED, WS_EX_TRANSPARENT,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{Error, Result, journal};

pub(crate) const PRIMARY_CLASS: PCWSTR = w!("Shell_TrayWnd");
/// The property of a taskbar that names the window of its buttons.
pub(crate) const TASK_BAND: PCWSTR = w!("TaskbandHWND");
const SECONDARY_CLASS: PCWSTR = w!("Shell_SecondaryTrayWnd");
const CLASS_NAME_CAPACITY: usize = 64;

/// The user's taskbar settings, saved on disk before Ledge changes them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SavedState {
    app_bar_flags: u32,
    /// The taskbars that could only be made transparent.
    #[serde(default)]
    faded: Vec<Faded>,
}

/// A taskbar as it was before it became transparent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Faded {
    window: usize,
    extended_style: isize,
}

/// Hides every taskbar. The first call saves the user's settings in `journal`.
///
/// # Errors
/// Fails when Explorer has no taskbar yet or when the journal cannot be written.
pub fn hide(journal: &Path) -> Result<()> {
    let primary = primary().ok_or(Error::TaskbarNotFound)?;
    // A journal left by a crash holds the real settings: never overwrite it.
    let saved = if let Some(saved) = journal::read::<SavedState>(journal)? {
        saved
    } else {
        let saved = SavedState {
            app_bar_flags: app_bar_flags(primary),
            faded: Vec::new(),
        };
        journal::write(journal, &saved)?;
        saved
    };
    // Auto-hide frees the work area. Setting it again would make Explorer show the bar.
    if app_bar_flags(primary) & ABS_AUTOHIDE == 0 {
        set_app_bar_flags(primary, ABS_AUTOHIDE);
    }
    for window in all() {
        conceal(window);
    }
    let still_seen: Vec<HWND> = all()
        .into_iter()
        .filter(|&window| is_seen(window))
        .collect();
    if still_seen.is_empty() {
        return Ok(());
    }
    fade(&still_seen, journal, saved)
}

fn fade(windows: &[HWND], journal: &Path, mut saved: SavedState) -> Result<()> {
    for &window in windows {
        let number = number_of(window);
        if !saved.faded.iter().any(|faded| faded.window == number) {
            // SAFETY: GetWindowLongPtrW accepts any handle and only reads.
            let extended_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
            saved.faded.push(Faded {
                window: number,
                extended_style,
            });
        }
    }
    journal::write(journal, &saved)?;
    let added = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0.cast_signed();
    for faded in &saved.faded {
        for &window in windows
            .iter()
            .filter(|&&window| number_of(window) == faded.window)
        {
            let style = faded.extended_style | added as isize;
            // SAFETY: only bits of the style change, and the journal holds the former ones.
            unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, style) };
            set_opacity(window, 0)?;
        }
    }
    Ok(())
}

/// Explorer may have started again since: its new windows are left alone.
fn give_back(faded: Faded) -> Result<()> {
    for window in all()
        .into_iter()
        .filter(|&window| number_of(window) == faded.window)
    {
        set_opacity(window, u8::MAX)?;
        // SAFETY: puts back the style that the window had.
        unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, faded.extended_style) };
    }
    Ok(())
}

fn usual_style(window: HWND) -> isize {
    // SAFETY: GetWindowLongPtrW accepts any handle and only reads.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    style & !((WS_EX_LAYERED | WS_EX_TRANSPARENT).0.cast_signed() as isize)
}

fn set_opacity(window: HWND, opacity: u8) -> Result<()> {
    // SAFETY: SetLayeredWindowAttributes accepts any handle; it fails on one that is gone.
    unsafe { SetLayeredWindowAttributes(window, COLORREF(0), opacity, LWA_ALPHA) }?;
    Ok(())
}

fn number_of(window: HWND) -> usize {
    window.0.addr()
}

/// Shows every taskbar with the settings saved in `journal`, then deletes it.
/// Does nothing when there is no journal.
///
/// # Errors
/// Fails, and keeps the journal, when Explorer has no taskbar or the journal is unreadable.
pub fn restore(journal: &Path) -> Result<()> {
    let Some(saved) = journal::read::<SavedState>(journal)? else {
        return Ok(());
    };
    let primary = primary().ok_or(Error::TaskbarNotFound)?;
    set_app_bar_flags(primary, saved.app_bar_flags);
    for window in all() {
        // SAFETY: ShowWindow accepts any handle; a stale one only makes the call a no-op.
        let _was_visible = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    }
    // Last: a failure here must not leave a taskbar hidden.
    for &faded in &saved.faded {
        give_back(faded)?;
    }
    // The journal was damaged: what they were is not known, but nobody can use them like this.
    for window in all().into_iter().filter(|&window| is_transparent(window)) {
        give_back(Faded {
            window: number_of(window),
            extended_style: usual_style(window),
        })?;
    }
    journal::delete(journal)
}

/// True when the user can see at least one taskbar.
#[must_use]
pub fn is_visible() -> bool {
    all().into_iter().any(is_seen)
}

fn is_seen(window: HWND) -> bool {
    // SAFETY: IsWindowVisible accepts any handle and only reads.
    unsafe { IsWindowVisible(window) }.as_bool() && !is_transparent(window)
}

fn is_transparent(window: HWND) -> bool {
    let mut opacity = u8::MAX;
    let mut flags = LWA_ALPHA;
    // SAFETY: both values outlive the call, which fails on a window that is not layered.
    let read = unsafe {
        GetLayeredWindowAttributes(window, None, Some(&raw mut opacity), Some(&raw mut flags))
    };
    read.is_ok() && flags.contains(LWA_ALPHA) && opacity == 0
}

pub(crate) fn primary() -> Option<HWND> {
    explorer_windows(PRIMARY_CLASS).into_iter().next()
}

/// The window of the buttons of Explorer, which receives what programs show on them.
pub(crate) fn task_band() -> Option<HWND> {
    // SAFETY: the name is static; a stale window gives a null value.
    let band = HWND(unsafe { GetPropW(primary()?, TASK_BAND) }.0);
    // Any program can change the property.
    (!band.is_invalid() && Some(process_of(band)) == explorer_process()).then_some(band)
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

/// Who owns a window that can receive the tray icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Receiver {
    Explorer,
    Ledge,
    OtherBar,
}

/// The windows of the class of the taskbar. The first one receives the icons.
pub(crate) fn receivers() -> Vec<Receiver> {
    let explorer = explorer_process();
    std::iter::successors(next_window(None, PRIMARY_CLASS), |&window| {
        next_window(Some(window), PRIMARY_CLASS)
    })
    .map(|window| match process_of(window) {
        process if Some(process) == explorer => Receiver::Explorer,
        process if process == std::process::id() => Receiver::Ledge,
        _ => Receiver::OtherBar,
    })
    .collect()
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::journal::{read, write};

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn journal_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ledge-{name}-{}.json", std::process::id()))
    }

    #[test]
    fn journal_round_trip_returns_saved_state() -> TestResult {
        let path = journal_path("round-trip");
        let state = SavedState {
            app_bar_flags: 1,
            faded: vec![Faded {
                window: 65_812,
                extended_style: 0x80,
            }],
        };
        write(&path, &state)?;
        assert_eq!(read(&path)?, Some(state));
        fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn journal_of_an_older_version_is_read() -> TestResult {
        let path = journal_path("older");
        fs::write(&path, r#"{"app_bar_flags": 1}"#)?;
        let expected = SavedState {
            app_bar_flags: 1,
            faded: Vec::new(),
        };
        assert_eq!(read(&path)?, Some(expected));
        fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn missing_journal_reads_as_none() -> TestResult {
        assert_eq!(read::<SavedState>(&journal_path("missing"))?, None);
        Ok(())
    }

    #[test]
    fn damaged_journal_gives_the_usual_taskbar_back() -> TestResult {
        let path = journal_path("damaged");
        fs::write(&path, "{")?;
        assert_eq!(read(&path)?, Some(SavedState::default()));
        fs::remove_file(path)?;
        Ok(())
    }
}
