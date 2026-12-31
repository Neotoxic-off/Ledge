//! Acts on the window the user chose.

use std::ffi::c_void;

use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    UI::{
        Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowRect, HWND_BOTTOM, IsHungAppWindow, PostMessageW,
            SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE,
            SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
            SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync, WM_CLOSE,
        },
    },
};

use super::{WindowId, WindowState, state};
use crate::{
    Error, Result,
    interop::{last_error, struct_size},
    surface::Bounds,
};

/// The borders change when a window reaches a screen with another scale: a second pass fixes that.
const MOVE_PASSES: usize = 2;

/// The window that receives the keyboard, if any.
#[must_use]
pub fn foreground() -> Option<WindowId> {
    // SAFETY: takes no argument and only reads.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then(|| WindowId::from_handle(window))
}

/// Brings a window to the front, and back on the screen when it was minimised.
///
/// # Errors
/// Fails when the window is gone or when Windows refuses to change the foreground window.
pub fn focus(window: WindowId) -> Result<()> {
    if state(window) == WindowState::Minimised {
        restore(window)?;
    }
    if set_foreground(window) {
        return Ok(());
    }
    // Windows only lets the process that sent or received the last input change the foreground.
    claim_last_input();
    if set_foreground(window) {
        Ok(())
    } else {
        Err(Error::FocusRefused)
    }
}

/// Minimises a window.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn minimise(window: WindowId) -> Result<()> {
    show(window, SW_MINIMIZE)
}

/// Makes a window fill the screen it is on.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn maximise(window: WindowId) -> Result<()> {
    show(window, SW_MAXIMIZE)
}

/// Gives a minimised or maximised window its previous size back.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn restore(window: WindowId) -> Result<()> {
    show(window, SW_RESTORE)
}

/// Asks a window to close. The program may ask the user to save first.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn close(window: WindowId) -> Result<()> {
    // SAFETY: WM_CLOSE carries no pointer; a stale handle makes the call fail.
    unsafe { PostMessageW(Some(window.handle()), WM_CLOSE, WPARAM(0), LPARAM(0)) }?;
    Ok(())
}

/// The rectangle the user sees, without the invisible borders used for resizing.
///
/// # Errors
/// Fails when the window is gone.
pub fn visible_bounds(window: WindowId) -> Result<Bounds> {
    visible_edges(window.handle()).map(bounds)
}

/// Moves and resizes a window so that the user sees it fill `target`. A minimised or maximised
/// window becomes a normal one.
///
/// # Errors
/// Fails when the window is gone, elevated or does not respond.
pub fn move_to(window: WindowId, target: Bounds) -> Result<()> {
    let handle = window.handle();
    check_responds(handle)?;
    if state(window) != WindowState::Normal {
        // SAFETY: a stale handle only makes the call a no-op.
        let _was_visible = unsafe { ShowWindow(handle, SW_SHOWNOACTIVATE) };
    }
    let target = edges(target);
    for _ in 0..MOVE_PASSES {
        let visible = visible_edges(handle)?;
        if visible == target {
            break;
        }
        place(handle, with_borders(target, visible, outer_edges(handle)?))?;
    }
    Ok(())
}

/// Puts a window behind all the others, without waiting for its program.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn send_to_back(window: WindowId) -> Result<()> {
    // SAFETY: a stale or protected window makes the call fail.
    unsafe {
        SetWindowPos(
            window.handle(),
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOOWNERZORDER | SWP_NOSIZE,
        )
    }?;
    Ok(())
}

/// Moves a window many times in a row, for the steps of an animation or to follow the pointer.
#[derive(Debug, Clone, Copy)]
pub struct Slide {
    window: WindowId,
    /// The invisible borders, read once: Windows reports the two rectangles of a moving window at
    /// different times.
    border: RECT,
}

impl Slide {
    /// # Errors
    /// Fails when the window is gone.
    pub fn new(window: WindowId) -> Result<Self> {
        let handle = window.handle();
        let (visible, outer) = (visible_edges(handle)?, outer_edges(handle)?);
        Ok(Self {
            window,
            border: with_borders(outer, visible, RECT::default()),
        })
    }

    /// Asks for the visible top left corner to be at `x` and `y`, without changing the size and without waiting for
    /// the program.
    ///
    /// # Errors
    /// Fails when the window is gone or elevated.
    pub fn move_to(self, x: i32, y: i32) -> Result<()> {
        // SAFETY: a stale or protected window makes the call fail.
        unsafe {
            SetWindowPos(
                self.window.handle(),
                None,
                x + self.border.left,
                y + self.border.top,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSIZE | SWP_NOZORDER,
            )
        }?;
        Ok(())
    }

    /// Moves and resizes the window, and returns the rectangle it took: a program may refuse to be that small. It
    /// waits for the program, so that a slow one never has several sizes to catch up with.
    ///
    /// # Errors
    /// Fails when the window is gone, elevated or does not respond.
    pub fn resize_to(self, target: Bounds) -> Result<Bounds> {
        let handle = self.window.handle();
        check_responds(handle)?;
        let none = RECT::default();
        place(handle, with_borders(edges(target), none, self.border))?;
        let outer = outer_edges(handle)?;
        Ok(bounds(with_borders(outer, self.border, none)))
    }
}

/// The rectangle of a window with its invisible borders.
pub(crate) fn outer_bounds(window: WindowId) -> Result<Bounds> {
    outer_edges(window.handle()).map(bounds)
}

fn outer_edges(window: HWND) -> Result<RECT> {
    let mut outer = RECT::default();
    // SAFETY: `outer` outlives the call, which only writes to it.
    unsafe { GetWindowRect(window, &raw mut outer) }?;
    Ok(outer)
}

fn visible_edges(window: HWND) -> Result<RECT> {
    let mut visible = RECT::default();
    // SAFETY: `visible` has the size given to the call, which only writes to it.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut visible).cast::<c_void>(),
            struct_size::<RECT>(),
        )
    }?;
    Ok(visible)
}

/// Grows `target` by the borders that separate `visible` from `outer`.
fn with_borders(target: RECT, visible: RECT, outer: RECT) -> RECT {
    RECT {
        left: target.left + outer.left - visible.left,
        top: target.top + outer.top - visible.top,
        right: target.right + outer.right - visible.right,
        bottom: target.bottom + outer.bottom - visible.bottom,
    }
}

pub(super) fn check_responds(window: HWND) -> Result<()> {
    // SAFETY: accepts any handle and only reads.
    if unsafe { IsHungAppWindow(window) }.as_bool() {
        return Err(Error::WindowNotResponding);
    }
    Ok(())
}

fn place(window: HWND, outer: RECT) -> Result<()> {
    // SAFETY: a stale or protected window makes the call fail.
    unsafe {
        SetWindowPos(
            window,
            None,
            outer.left,
            outer.top,
            outer.right - outer.left,
            outer.bottom - outer.top,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        )
    }?;
    Ok(())
}

fn edges(bounds: Bounds) -> RECT {
    RECT {
        left: bounds.x,
        top: bounds.y,
        right: bounds.x.saturating_add_unsigned(bounds.width),
        bottom: bounds.y.saturating_add_unsigned(bounds.height),
    }
}

pub(super) fn bounds(edges: RECT) -> Bounds {
    Bounds {
        x: edges.left,
        y: edges.top,
        width: edges.right.abs_diff(edges.left),
        height: edges.bottom.abs_diff(edges.top),
    }
}

/// Does not wait for the window, which may hang.
pub(super) fn show(window: WindowId, command: SHOW_WINDOW_CMD) -> Result<()> {
    // SAFETY: a stale or protected window makes the call fail.
    unsafe { ShowWindowAsync(window.handle(), command) }
        .ok()
        .map_err(|_| last_error())
}

fn set_foreground(window: WindowId) -> bool {
    // SAFETY: a stale window makes the call fail.
    unsafe { SetForegroundWindow(window.handle()) }.as_bool()
}

/// Sends a mouse event that neither moves nor clicks.
fn claim_last_input() {
    let nothing = INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    };
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: `nothing` is a valid mouse input and its size is given.
    unsafe { SendInput(&[nothing], size) };
}

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::{
        super::test_window::{TestWindow, pump_until},
        *,
    };

    fn rectangle(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn borders_are_added_around_the_target() {
        let visible = rectangle(107, 100, 493, 493);
        let outer = rectangle(100, 100, 500, 500);
        assert_eq!(
            with_borders(rectangle(0, 0, 960, 540), visible, outer),
            rectangle(-7, 0, 967, 547)
        );
    }

    #[test]
    fn own_window_moves_minimises_and_closes() -> Result<()> {
        let window = TestWindow::create(w!("Ledge control test"))?;
        let target = Bounds {
            x: -19_000,
            y: -19_000,
            width: 640,
            height: 480,
        };
        move_to(window.id(), target)?;
        assert_eq!(visible_bounds(window.id())?, target);
        Slide::new(window.id())?.move_to(-19_500, -19_200)?;
        let moved = Bounds {
            x: -19_500,
            y: -19_200,
            ..target
        };
        assert!(pump_until(
            || visible_bounds(window.id()).ok() == Some(moved)
        ));
        let smaller = Bounds {
            width: 320,
            height: 240,
            ..target
        };
        let slide = Slide::new(window.id())?;
        assert_eq!(slide.resize_to(smaller)?, smaller);
        let too_small = Bounds {
            width: 1,
            ..smaller
        };
        assert!(slide.resize_to(too_small)?.width > 1);
        minimise(window.id())?;
        assert!(pump_until(|| state(window.id()) == WindowState::Minimised));
        close(window.id())?;
        assert!(pump_until(|| outer_bounds(window.id()).is_err()));
        assert!(minimise(window.id()).is_err());
        Ok(())
    }
}
