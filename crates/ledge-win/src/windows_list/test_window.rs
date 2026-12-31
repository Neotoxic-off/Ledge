//! A real window for the tests, placed outside every screen.

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
            WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    },
    core::{PCWSTR, w},
};

use super::WindowId;
use crate::Result;

const OUTSIDE: i32 = -20_000;
const SIZE: i32 = 400;
const DEADLINE: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(5);

pub(super) struct TestWindow(HWND);

impl TestWindow {
    pub(super) fn create(title: PCWSTR) -> Result<Self> {
        // SAFETY: the class belongs to Windows and the strings are null-terminated.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                title,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                OUTSIDE,
                OUTSIDE,
                SIZE,
                SIZE,
                None,
                None,
                None,
                None,
            )
        }?;
        Ok(Self(window))
    }

    pub(super) fn id(&self) -> WindowId {
        WindowId::from_handle(self.0)
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread; it may already be closed.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}

/// Runs the message loop until `done` or a deadline. Returns whether `done` became true.
pub(crate) fn pump_until(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() && start.elapsed() < DEADLINE {
        let mut message = MSG::default();
        // SAFETY: `message` outlives the call, which only writes to it.
        while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: `message` was filled in by PeekMessageW.
            unsafe { DispatchMessageW(&raw const message) };
        }
        std::thread::sleep(PAUSE);
    }
    done()
}
