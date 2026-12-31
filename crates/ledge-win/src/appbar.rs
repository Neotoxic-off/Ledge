//! Reserves a strip of the screen, so that maximised windows stop at the bar.

use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Shell::{
        ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
        SHAppBarMessage,
    },
    UI::WindowsAndMessaging::WM_APP,
};

use crate::{
    Error, Result,
    surface::{Bounds, Surface, SurfaceId},
};

/// Sent by Explorer to the window that owns a reservation.
pub(crate) const WM_RESERVATION: u32 = WM_APP + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

/// A strip kept free of other windows until this value is dropped.
pub struct Reservation {
    window: HWND,
}

impl Reservation {
    /// # Errors
    /// Fails when Explorer refuses the registration.
    pub fn new(surface: &Surface) -> Result<Self> {
        let SurfaceId(handle) = surface.id();
        let window = HWND(handle as *mut core::ffi::c_void);
        let mut request = request_for(window);
        // SAFETY: `request` is a valid APPBARDATA with its size set.
        if unsafe { SHAppBarMessage(ABM_NEW, &raw mut request) } == 0 {
            return Err(Error::ReservationRefused);
        }
        Ok(Self { window })
    }

    /// Reserves `thickness` pixels along `edge` of the monitor.
    pub fn reserve(&self, monitor: Bounds, edge: Edge, thickness: u32) {
        let mut request = request_for(self.window);
        let strip = strip(monitor, edge, thickness);
        request.uEdge = match edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
        };
        request.rc = strip;
        // SAFETY: `request` is a valid APPBARDATA with its size, edge and rectangle set.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &raw mut request) };
        // Explorer may move the strip past another bar; keep its thickness.
        let height = strip.bottom - strip.top;
        match edge {
            Edge::Top => request.rc.bottom = request.rc.top + height,
            Edge::Bottom => request.rc.top = request.rc.bottom - height,
        }
        // SAFETY: as above.
        unsafe { SHAppBarMessage(ABM_SETPOS, &raw mut request) };
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut request = request_for(self.window);
        // SAFETY: `request` is a valid APPBARDATA; an unknown window is ignored.
        unsafe { SHAppBarMessage(ABM_REMOVE, &raw mut request) };
    }
}

fn request_for(window: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: u32::try_from(size_of::<APPBARDATA>()).unwrap_or(0),
        hWnd: window,
        uCallbackMessage: WM_RESERVATION,
        ..Default::default()
    }
}

fn strip(monitor: Bounds, edge: Edge, thickness: u32) -> RECT {
    let right = monitor.x.saturating_add_unsigned(monitor.width);
    let bottom = monitor.y.saturating_add_unsigned(monitor.height);
    let (top, bottom) = match edge {
        Edge::Top => (monitor.y, monitor.y.saturating_add_unsigned(thickness)),
        Edge::Bottom => (bottom.saturating_sub_unsigned(thickness), bottom),
    };
    RECT {
        left: monitor.x,
        top,
        right,
        bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_follows_the_edge_of_a_monitor_left_of_the_primary() {
        let monitor = Bounds {
            x: -1080,
            y: -418,
            width: 1080,
            height: 1920,
        };
        let sides = |edge| {
            let area = strip(monitor, edge, 40);
            (area.left, area.top, area.right, area.bottom)
        };
        assert_eq!(sides(Edge::Top), (-1080, -418, 0, -378));
        assert_eq!(sides(Edge::Bottom), (-1080, 1462, 0, 1502));
    }
}
