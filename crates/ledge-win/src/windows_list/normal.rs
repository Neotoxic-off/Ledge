//! Where a minimised or maximised window goes back to.

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::{
            GetWindowPlacement, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, WINDOWPLACEMENT,
        },
    },
};

use super::{Sizing, WindowId, WindowState, control::bounds, sizing, state, visible_bounds};
use crate::{Result, interop::struct_size, surface::Bounds};

/// The part of the resizing border that stays visible.
const VISIBLE_BORDER: i32 = 1;

/// The rectangle the user sees when the window is neither minimised nor maximised, even if it is
/// now.
///
/// # Errors
/// Fails when the window is gone.
pub fn normal_bounds(window: WindowId) -> Result<Bounds> {
    if state(window) == WindowState::Normal {
        return visible_bounds(window);
    }
    let mut placement = WINDOWPLACEMENT {
        length: struct_size::<WINDOWPLACEMENT>(),
        ..Default::default()
    };
    // SAFETY: the length is set and `placement` outlives the call.
    unsafe { GetWindowPlacement(window.handle(), &raw mut placement) }?;
    let border = match sizing(window) {
        Sizing::Resizable => invisible_border(window.handle()),
        Sizing::Fixed => 0,
    };
    let origin = workspace_origin(window.handle());
    Ok(bounds(without_borders(
        placement.rcNormalPosition,
        origin,
        border,
    )))
}

/// `GetWindowPlacement` counts from the corner of the work area, not of the screen.
fn workspace_origin(window: HWND) -> (i32, i32) {
    // SAFETY: accepts any handle and only reads.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    let mut details = MONITORINFO {
        cbSize: struct_size::<MONITORINFO>(),
        ..Default::default()
    };
    // SAFETY: cbSize is set and `details` outlives the call. On failure both corners stay equal.
    let _described = unsafe { GetMonitorInfoW(monitor, &raw mut details) };
    (
        details.rcWork.left - details.rcMonitor.left,
        details.rcWork.top - details.rcMonitor.top,
    )
}

/// The border that Windows adds outside a window, for the pointer only.
fn invisible_border(window: HWND) -> i32 {
    // SAFETY: accepts any handle and only reads.
    let dpi = unsafe { GetDpiForWindow(window) };
    // SAFETY: takes no pointer.
    let frame = unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) };
    // SAFETY: takes no pointer.
    let padding = unsafe { GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
    (frame + padding - VISIBLE_BORDER).max(0)
}

/// There is no invisible border at the top.
fn without_borders(outer: RECT, origin: (i32, i32), border: i32) -> RECT {
    RECT {
        left: outer.left + origin.0 + border,
        top: outer.top + origin.1,
        right: outer.right + origin.0 - border,
        bottom: outer.bottom + origin.1 - border,
    }
}

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::{
        super::{
            minimise, move_to,
            test_window::{TestWindow, pump_until},
        },
        *,
    };

    #[test]
    fn borders_and_the_work_area_are_taken_into_account() {
        let outer = RECT {
            left: 0,
            top: 0,
            right: 500,
            bottom: 400,
        };
        let expected = RECT {
            left: 7,
            top: 52,
            right: 493,
            bottom: 445,
        };
        assert_eq!(without_borders(outer, (0, 52), 7), expected);
    }

    #[test]
    fn a_minimised_window_remembers_its_size() -> Result<()> {
        let window = TestWindow::create(w!("Ledge normal test"))?;
        let target = Bounds {
            x: -19_000,
            y: -19_000,
            width: 640,
            height: 480,
        };
        move_to(window.id(), target)?;
        assert_eq!(normal_bounds(window.id())?, target);
        minimise(window.id())?;
        assert!(pump_until(|| state(window.id()) == WindowState::Minimised));
        let remembered = normal_bounds(window.id())?;
        assert_eq!((remembered.width, remembered.height), (640, 480));
        Ok(())
    }
}
