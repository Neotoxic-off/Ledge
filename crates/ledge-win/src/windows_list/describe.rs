//! Decides whether a window belongs in the bar, and reads its identity.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW,
                MonitorFromWindow,
            },
        },
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Com::StructuredStorage::PropVariantToStringAlloc,
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::{
                FindWindowExW, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetWindow, GetWindowLongPtrW,
                GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
                WINDOW_EX_STYLE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_THICKFRAME,
            },
        },
    },
    core::w,
};

use super::{Sizing, WindowId, WindowInfo, state};
use crate::{
    apps::AppId,
    interop::{struct_size, take_string, text_until_zero},
    process::{Elevation, Process, ProcessId},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ownership {
    Independent,
    Owned,
}

/// `None` when the window does not belong in a taskbar.
pub(super) fn describe(window: HWND) -> Option<WindowInfo> {
    if !is_shown(window) || !has_taskbar_button(extended_style(window), ownership(window)) {
        return None;
    }
    let title = title(window)?;
    let id = WindowId::from_handle(window);
    let process_id = process_of(app_window(window));
    let process = Process::open(process_id).ok();
    Some(WindowInfo {
        id,
        title,
        process: process_id,
        program: process.as_ref().and_then(Process::path),
        app: declared_app(window).or_else(|| process.as_ref().and_then(Process::app_id)),
        monitor: monitor_name(window),
        state: state(id),
        elevation: process
            .and_then(|process| process.elevation().ok())
            .unwrap_or(Elevation::Standard),
    })
}

/// True for a window that stays in front of the others, such as a small video or a widget.
#[must_use]
pub fn is_topmost(window: WindowId) -> bool {
    extended_style(window.handle()).contains(WS_EX_TOPMOST)
}

/// Reads whether a window has the borders used for resizing.
#[must_use]
pub fn sizing(window: WindowId) -> Sizing {
    // SAFETY: accepts any handle and only reads.
    let bits = unsafe { GetWindowLongPtrW(window.handle(), GWL_STYLE) };
    // Windows extends the sign of the 32-bit style: only its low half counts.
    if bits.cast_unsigned() & usize::try_from(WS_THICKFRAME.0).unwrap_or(0) == 0 {
        Sizing::Fixed
    } else {
        Sizing::Resizable
    }
}

/// The process that created a window.
pub(crate) fn process_of(window: HWND) -> ProcessId {
    let mut process = 0_u32;
    // SAFETY: `process` outlives the call; a stale window leaves it at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    ProcessId(process)
}

/// A cloaked window counts as visible for Windows, but nothing of it is on the screen.
fn is_shown(window: HWND) -> bool {
    // SAFETY: accepts any handle and only reads.
    let visible = unsafe { IsWindowVisible(window) }.as_bool();
    let mut cloaked = 0_u32;
    // SAFETY: `cloaked` has the size given to the call, which only writes to it.
    let answer = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            struct_size::<u32>(),
        )
    };
    visible && (answer.is_err() || cloaked == 0)
}

fn ownership(window: HWND) -> Ownership {
    // SAFETY: accepts any handle and only reads.
    match unsafe { GetWindow(window, GW_OWNER) } {
        Ok(_) => Ownership::Owned,
        Err(_) => Ownership::Independent,
    }
}

pub(super) fn extended_style(window: HWND) -> WINDOW_EX_STYLE {
    // SAFETY: accepts any handle and only reads.
    let bits = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    WINDOW_EX_STYLE(u32::try_from(bits).unwrap_or(0))
}

/// The rule of the Windows taskbar: an "app window" always has a button; dialogs, tool windows and
/// windows that cannot be activated do not.
fn has_taskbar_button(style: WINDOW_EX_STYLE, ownership: Ownership) -> bool {
    style.contains(WS_EX_APPWINDOW)
        || (ownership == Ownership::Independent
            && !style.contains(WS_EX_TOOLWINDOW)
            && !style.contains(WS_EX_NOACTIVATE))
}

fn title(window: HWND) -> Option<String> {
    // SAFETY: accepts any handle and only reads.
    let length = unsafe { GetWindowTextLengthW(window) };
    let mut buffer = vec![0_u16; usize::try_from(length).ok()? + 1];
    // SAFETY: the buffer outlives the call, which receives its length.
    unsafe { GetWindowTextW(window, &mut buffer) };
    Some(text_until_zero(&buffer)).filter(|title| !title.is_empty())
}

/// Windows draws the frame of a Store app from another process: the app itself is a child of it.
fn app_window(frame: HWND) -> HWND {
    // SAFETY: the class name is static; a stale frame makes the call fail.
    unsafe { FindWindowExW(Some(frame), None, w!("Windows.UI.Core.CoreWindow"), None) }
        .unwrap_or(frame)
}

fn declared_app(window: HWND) -> Option<AppId> {
    // SAFETY: COM is started by `list`; a stale window makes the call fail.
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    // SAFETY: the key is a static value.
    let value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    // SAFETY: `value` is a valid property that outlives the call.
    let text = take_string(unsafe { PropVariantToStringAlloc(&raw const value) }.ok()?);
    (!text.is_empty()).then_some(AppId(text))
}

fn monitor_name(window: HWND) -> Option<String> {
    // SAFETY: accepts any handle and only reads.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    let mut details = MONITORINFOEXW::default();
    details.monitorInfo.cbSize = struct_size::<MONITORINFOEXW>();
    let destination = (&raw mut details).cast::<MONITORINFO>();
    // SAFETY: cbSize announces the extended structure, which `destination` points to.
    unsafe { GetMonitorInfoW(monitor, destination) }
        .as_bool()
        .then(|| text_until_zero(&details.szDevice))
}

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::{super::test_window::TestWindow, *};

    #[test]
    fn an_ordinary_window_can_be_resized() -> crate::Result<()> {
        let window = TestWindow::create(w!("Ledge sizing test"))?;
        assert_eq!(sizing(window.id()), Sizing::Resizable);
        Ok(())
    }

    #[test]
    fn taskbar_button_follows_the_windows_rules() {
        let plain = WINDOW_EX_STYLE(0);
        let cases = [
            (plain, Ownership::Independent, true),
            (plain, Ownership::Owned, false),
            (WS_EX_TOOLWINDOW, Ownership::Independent, false),
            (WS_EX_NOACTIVATE, Ownership::Independent, false),
            (WS_EX_APPWINDOW, Ownership::Owned, true),
            (
                WS_EX_APPWINDOW | WS_EX_NOACTIVATE,
                Ownership::Independent,
                true,
            ),
        ];
        for (style, ownership, expected) in cases {
            assert_eq!(
                has_taskbar_button(style, ownership),
                expected,
                "{style:?} {ownership:?}"
            );
        }
    }
}
