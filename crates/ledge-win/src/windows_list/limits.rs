//! The smallest size that a program accepts for its window.

use windows::Win32::{
    Foundation::{LPARAM, POINT, WPARAM},
    UI::WindowsAndMessaging::{
        GetSystemMetrics, MINMAXINFO, SM_CXMAXTRACK, SM_CXMINTRACK, SM_CYMAXTRACK, SM_CYMINTRACK,
        SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETMINMAXINFO,
    },
};

use super::WindowId;

/// A program that is busy is not waited for: its limit shows once its window refuses a size.
const ANSWER_TIMEOUT_MS: u32 = 30;

/// Asks a program for the least width and height of its window. `None` when it does not answer or has more rights.
#[must_use]
pub fn least_size(window: WindowId) -> Option<(i32, i32)> {
    // SAFETY: only reads a number.
    let metric = |index| unsafe { GetSystemMetrics(index) };
    // Programs change the usual values, as when Windows asks.
    let mut limits = MINMAXINFO {
        ptMinTrackSize: POINT {
            x: metric(SM_CXMINTRACK),
            y: metric(SM_CYMINTRACK),
        },
        ptMaxTrackSize: POINT {
            x: metric(SM_CXMAXTRACK),
            y: metric(SM_CYMAXTRACK),
        },
        ..Default::default()
    };
    let answer = LPARAM((&raw mut limits).expose_provenance().cast_signed());
    // SAFETY: Windows copies this structure to the other program and back before the call returns.
    let result = unsafe {
        SendMessageTimeoutW(
            window.handle(),
            WM_GETMINMAXINFO,
            WPARAM(0),
            answer,
            SMTO_ABORTIFHUNG,
            ANSWER_TIMEOUT_MS,
            None,
        )
    };
    (result.0 != 0).then_some((limits.ptMinTrackSize.x, limits.ptMinTrackSize.y))
}

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::*;
    use crate::windows_list::test_window::TestWindow;

    #[test]
    fn a_window_tells_its_least_size() {
        let window = TestWindow::create(w!("Ledge least size test"));
        let least = window.ok().and_then(|window| least_size(window.id()));
        assert!(least.is_some_and(|(width, height)| width > 0 && height > 0));
    }
}
