//! Messages of a thread that runs shell extensions: their windows live on it.

use std::{
    ptr,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            DispatchMessageW, EnumThreadWindows, IsWindowVisible, MSG, MWMO_INPUTAVAILABLE,
            MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, TranslateMessage,
        },
    },
    core::BOOL,
};

/// A command may open its window a little after it returns.
const GRACE: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(100);

/// Waits at most `period`, and handles the messages that arrive.
pub fn pump_messages(period: Duration) {
    let period = u32::try_from(period.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: no handle is passed.
    unsafe { MsgWaitForMultipleObjectsEx(None, period, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    let mut message = MSG::default();
    // SAFETY: `message` outlives the call, which only writes to it.
    while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        // SAFETY: `message` was filled in by Windows.
        let _translated = unsafe { TranslateMessage(&raw const message) };
        // SAFETY: as above.
        unsafe { DispatchMessageW(&raw const message) };
    }
}

/// Keeps the windows of this thread alive until the user closes them.
pub fn pump_until_windows_close() {
    let start = Instant::now();
    while start.elapsed() < GRACE || has_visible_window() {
        pump_messages(STEP);
    }
}

fn has_visible_window() -> bool {
    let mut is_found = false;
    let destination = LPARAM((&raw mut is_found).expose_provenance().cast_signed());
    // SAFETY: takes no argument.
    let thread = unsafe { GetCurrentThreadId() };
    // SAFETY: `note_visible` receives `is_found`, which outlives this synchronous call.
    let _all_seen = unsafe { EnumThreadWindows(thread, Some(note_visible), destination) };
    is_found
}

extern "system" fn note_visible(window: HWND, destination: LPARAM) -> BOOL {
    // SAFETY: accepts any handle and only reads.
    let is_visible = unsafe { IsWindowVisible(window) }.as_bool();
    if is_visible {
        let is_found = ptr::with_exposed_provenance_mut::<bool>(destination.0.cast_unsigned());
        // SAFETY: the caller passed a pointer to its own value, which nothing else uses.
        unsafe { *is_found = true };
    }
    (!is_visible).into()
}
