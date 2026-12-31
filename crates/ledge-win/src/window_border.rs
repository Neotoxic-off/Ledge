//! The colour of the thin border that Windows draws around a window.

use std::ffi::c_void;

use windows::Win32::{
    Foundation::COLORREF,
    Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DwmSetWindowAttribute},
};

use crate::{Result, interop::struct_size, windows_list::WindowId};

/// A window whose border has another colour until this is dropped.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the border gets its own colour back once this is dropped"]
pub struct ColoredBorder {
    window: WindowId,
}

impl ColoredBorder {
    /// # Errors
    /// Fails when the window has closed or belongs to a program with more rights.
    pub fn new(window: WindowId, (red, green, blue): (u8, u8, u8)) -> Result<Self> {
        set_color(window, COLORREF(u32::from_le_bytes([red, green, blue, 0])))?;
        Ok(Self { window })
    }

    #[must_use]
    pub const fn window(&self) -> WindowId {
        self.window
    }
}

impl Drop for ColoredBorder {
    fn drop(&mut self) {
        // It only fails when the window has closed.
        let _is_reset = set_color(self.window, COLORREF(DWMWA_COLOR_DEFAULT));
    }
}

fn set_color(window: WindowId, color: COLORREF) -> Result<()> {
    // SAFETY: `color` has the type and the size of this attribute, and outlives the call.
    Ok(unsafe {
        DwmSetWindowAttribute(
            window.handle(),
            DWMWA_BORDER_COLOR,
            (&raw const color).cast::<c_void>(),
            struct_size::<COLORREF>(),
        )
    }?)
}
