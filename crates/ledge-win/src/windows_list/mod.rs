//! The windows that deserve a button in the bar.

mod control;
mod describe;
mod limits;
mod loans;
mod normal;
mod watch;

use std::{path::PathBuf, ptr};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT},
        UI::WindowsAndMessaging::{
            EnumWindows, GA_ROOT, GetAncestor, IsIconic, IsZoomed, WindowFromPoint,
        },
    },
    core::BOOL,
};

pub(crate) use control::outer_bounds;
pub use control::{
    Slide, close, focus, foreground, maximise, minimise, move_to, restore, visible_bounds,
};
pub(crate) use describe::process_of;
pub use describe::{is_topmost, sizing};
pub use limits::least_size;
pub use loans::{LoanKind, Loans, give_all_back, hide, is_shown, set_opacity, unhide};
pub use normal::normal_bounds;
pub(crate) use watch::watch_moves;
pub use watch::{WindowChange, WindowWatcher, watch};

use crate::{
    Result,
    apps::AppId,
    interop::ensure_com,
    process::{Elevation, ProcessId},
};

/// Identifies a window until it closes. Windows may reuse the number later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(usize);

impl WindowId {
    pub(crate) fn from_handle(window: HWND) -> Self {
        Self(window.0.expose_provenance())
    }

    /// The window that a message names in its last parameter.
    pub(crate) const fn from_message(value: LPARAM) -> Self {
        Self(value.0.cast_unsigned())
    }

    /// The window that another program named by its 32-bit number.
    #[must_use]
    pub const fn from_number(number: u32) -> Self {
        Self(number as usize)
    }

    pub(crate) fn handle(self) -> HWND {
        HWND(ptr::with_exposed_provenance_mut(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Minimised,
    Maximised,
}

/// Whether the user can give a window another size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sizing {
    Resizable,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: WindowId,
    pub title: String,
    pub process: ProcessId,
    /// `None` when Windows protects the process.
    pub program: Option<PathBuf>,
    /// The application id, when the window or its package declares one.
    pub app: Option<AppId>,
    /// The name of the screen that shows most of the window, as in `Monitor::name`.
    pub monitor: Option<String>,
    pub state: WindowState,
    pub elevation: Elevation,
}

/// Lists the windows of the current desktop that a taskbar would show, from front to back.
///
/// # Errors
/// Fails when Windows cannot enumerate the windows.
pub fn list() -> Result<Vec<WindowInfo>> {
    ensure_com()?;
    let mut windows: Vec<HWND> = Vec::new();
    let destination = LPARAM((&raw mut windows).expose_provenance().cast_signed());
    // SAFETY: `collect` receives `windows`, which outlives this synchronous call.
    unsafe { EnumWindows(Some(collect), destination) }?;
    Ok(windows.into_iter().filter_map(describe::describe).collect())
}

/// The window that is seen at a point of the screen. `None` when it is the desktop, a menu or
/// something else that a taskbar would not show.
#[must_use]
pub fn at((x, y): (i32, i32)) -> Option<WindowInfo> {
    ensure_com().ok()?;
    // SAFETY: takes no pointer.
    let part = unsafe { WindowFromPoint(POINT { x, y }) };
    // SAFETY: accepts any handle and only reads.
    describe::describe(unsafe { GetAncestor(part, GA_ROOT) })
}

/// Whether a window is minimised, maximised or neither.
#[must_use]
pub fn state(window: WindowId) -> WindowState {
    // SAFETY: accepts any handle and only reads.
    if unsafe { IsIconic(window.handle()) }.as_bool() {
        return WindowState::Minimised;
    }
    // SAFETY: accepts any handle and only reads.
    if unsafe { IsZoomed(window.handle()) }.as_bool() {
        return WindowState::Maximised;
    }
    WindowState::Normal
}

extern "system" fn collect(window: HWND, destination: LPARAM) -> BOOL {
    let windows = ptr::with_exposed_provenance_mut::<Vec<HWND>>(destination.0.cast_unsigned());
    // SAFETY: `list` passed a pointer to its own vector, which nothing else uses meanwhile.
    unsafe { &mut *windows }.push(window);
    true.into()
}

#[cfg(test)]
pub(crate) mod test_window;

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::{test_window::TestWindow, *};

    #[test]
    fn own_window_is_listed_with_its_identity() -> Result<()> {
        let window = TestWindow::create(w!("Ledge list test"))?;
        let own = list()?.into_iter().find(|info| info.id == window.id());
        let own = own.ok_or(crate::Error::WindowNotResponding)?;
        assert_eq!(own.title, "Ledge list test");
        assert_eq!(own.process, ProcessId(std::process::id()));
        assert_eq!(own.program, std::env::current_exe().ok());
        assert_eq!(own.state, WindowState::Normal);
        Ok(())
    }
}
