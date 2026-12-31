//! A question in a window of Windows, for when Ledge has no window of its own.

use windows::{
    Win32::UI::WindowsAndMessaging::{
        IDNO, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNOCANCEL,
        MessageBoxW,
    },
    core::HSTRING,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// Cancelled, or closed without an answer.
    Neither,
}

/// Waits for the answer. "Yes" is chosen by the Enter key.
#[must_use]
pub fn ask(title: &str, text: &str) -> Answer {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let style = MB_YESNOCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND;
    // SAFETY: both strings are null-terminated and outlive the call.
    match unsafe { MessageBoxW(None, &text, &title, style) } {
        IDYES => Answer::Yes,
        IDNO => Answer::No,
        _ => Answer::Neither,
    }
}

/// Waits until the user has read a message.
pub fn tell(title: &str, text: &str) {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let style = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND;
    // SAFETY: both strings are null-terminated and outlive the call.
    let _closed = unsafe { MessageBoxW(None, &text, &title, style) };
}
