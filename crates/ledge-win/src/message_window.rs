//! An invisible window that only receives messages.

use windows::{
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
    core::PCWSTR,
};

use crate::Result;

/// Destroyed on drop, on the thread that created it.
pub(crate) struct MessageWindow(HWND);

impl MessageWindow {
    /// `class` is the name of a registered window class.
    pub(crate) fn create(class: PCWSTR) -> Result<Self> {
        // SAFETY: a null name returns this executable's module.
        let module = unsafe { GetModuleHandleW(None) }?;
        // SAFETY: `class` is null-terminated and no creation data is passed.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(module.into()),
                None,
            )
        }?;
        Ok(Self(window))
    }

    pub(crate) fn handle(&self) -> HWND {
        self.0
    }
}

impl Drop for MessageWindow {
    fn drop(&mut self) {
        // SAFETY: the window is owned by this value, which cannot leave its thread.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}
