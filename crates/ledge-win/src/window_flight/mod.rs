//! What a window that flies to its icon needs, all from outside the program that owns it.
//!
//! [`Flight`] moves a live picture of the window. [`StillWindow`] stops the animation of Windows
//! for that window meanwhile. [`IconPlaces`] tells Windows where the icon is, for the animations
//! that Ledge does not start.

mod icon_places;
mod overlay;

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
        },
        UI::WindowsAndMessaging::{GetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED},
    },
    core::BOOL,
};

use crate::{
    Result,
    interop::{last_error, struct_size},
    surface::Bounds,
    windows_list::WindowId,
};
pub use icon_places::IconPlaces;
pub use overlay::{Flight, Pose};

/// Windows shows and hides this window at once, until the value is dropped.
#[must_use = "the animation of Windows comes back once this is dropped"]
pub struct StillWindow(WindowId);

impl StillWindow {
    /// # Errors
    /// Fails when Windows keeps the window of another program from being changed.
    pub fn hold(window: WindowId) -> Result<Self> {
        set_transitions_disabled(window, true)?;
        Ok(Self(window))
    }

    #[must_use]
    pub const fn window(&self) -> WindowId {
        self.0
    }
}

impl Drop for StillWindow {
    fn drop(&mut self) {
        // It only fails when the window has closed.
        let _is_set = set_transitions_disabled(self.0, false);
    }
}

fn set_transitions_disabled(window: WindowId, is_disabled: bool) -> Result<()> {
    let value = BOOL::from(is_disabled);
    // SAFETY: `value` has the type and the size of this attribute, and outlives the call.
    Ok(unsafe {
        DwmSetWindowAttribute(
            window.handle(),
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const value).cast::<c_void>(),
            struct_size::<BOOL>(),
        )
    }?)
}

/// Where a minimised window will be once restored. Its invisible borders are included.
///
/// # Errors
/// Fails when the window is gone.
pub fn restored_bounds(window: WindowId) -> Result<Bounds> {
    let mut placement = WINDOWPLACEMENT {
        length: struct_size::<WINDOWPLACEMENT>(),
        ..Default::default()
    };
    // SAFETY: `placement` has its size set and outlives the call.
    unsafe { GetWindowPlacement(window.handle(), &raw mut placement) }?;
    let normal = placement.rcNormalPosition;
    let mut monitor = MONITORINFO {
        cbSize: struct_size::<MONITORINFO>(),
        ..Default::default()
    };
    // SAFETY: `normal` outlives the call; a monitor is always returned.
    let handle = unsafe { MonitorFromRect(&raw const normal, MONITOR_DEFAULTTONEAREST) };
    // SAFETY: `monitor` has its size set and outlives the call.
    if !unsafe { GetMonitorInfoW(handle, &raw mut monitor) }.as_bool() {
        return Err(last_error());
    }
    if placement.flags.contains(WPF_RESTORETOMAXIMIZED) {
        return Ok(bounds(monitor.rcWork, POINT::default()));
    }
    // This rectangle is measured from the free area of the screen, not from the screen.
    let offset = POINT {
        x: monitor.rcWork.left - monitor.rcMonitor.left,
        y: monitor.rcWork.top - monitor.rcMonitor.top,
    };
    Ok(bounds(normal, offset))
}

fn bounds(edges: RECT, offset: POINT) -> Bounds {
    Bounds {
        x: edges.left + offset.x,
        y: edges.top + offset.y,
        width: edges.right.abs_diff(edges.left),
        height: edges.bottom.abs_diff(edges.top),
    }
}
