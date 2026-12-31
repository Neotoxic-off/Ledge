//! A live picture of a window, drawn by Windows over everything else. Clicks go through it.

use std::sync::OnceLock;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
            DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
            DwmUpdateThumbnailProperties,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE,
            ShowWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use crate::{Error, Result, interop::last_error, surface::Bounds, windows_list::WindowId};

const CLASS: PCWSTR = w!("Ledge.Flight");
/// Windows reduces some minimised windows to their title: that picture must not fly.
const SMALLEST_PICTURE: i32 = 64;

/// Where the picture is and how visible it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pose {
    /// In real pixels of the screen.
    pub place: Bounds,
    /// 0 is invisible, 255 opaque.
    pub opacity: u8,
}

pub struct Flight {
    // Declared first: the picture goes away before the window that shows it.
    picture: Picture,
    overlay: Overlay,
}

impl Flight {
    /// Prepares the picture of `window`, which will move inside `area`.
    ///
    /// # Errors
    /// Fails when Windows has no picture of this window.
    pub fn prepare(window: WindowId, area: Bounds) -> Result<Self> {
        let overlay = Overlay::create(area)?;
        // SAFETY: the overlay belongs to this process; a stale source makes the call fail.
        let picture = Picture(unsafe { DwmRegisterThumbnail(overlay.window, window.handle()) }?);
        // SAFETY: the picture is registered.
        let size = unsafe { DwmQueryThumbnailSourceSize(picture.0) }?;
        if size.cx.min(size.cy) < SMALLEST_PICTURE {
            return Err(Error::NoWindowPicture);
        }
        Ok(Self { picture, overlay })
    }

    /// # Errors
    /// Fails when the window has closed.
    pub fn show(&self, pose: Pose) -> Result<()> {
        let (left, top) = (
            pose.place.x - self.overlay.area.x,
            pose.place.y - self.overlay.area.y,
        );
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: RECT {
                left,
                top,
                right: left.saturating_add_unsigned(pose.place.width),
                bottom: top.saturating_add_unsigned(pose.place.height),
            },
            opacity: pose.opacity,
            fVisible: true.into(),
            ..Default::default()
        };
        // SAFETY: the picture is registered and `properties` outlives the call.
        Ok(unsafe { DwmUpdateThumbnailProperties(self.picture.0, &raw const properties) }?)
    }
}

struct Picture(isize);

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the picture is owned by this value and removed only here.
        let _removed = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

struct Overlay {
    window: HWND,
    area: Bounds,
}

impl Overlay {
    fn create(area: Bounds) -> Result<Self> {
        register_class()?;
        // SAFETY: a null name returns this executable's module.
        let module = unsafe { GetModuleHandleW(None) }?;
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;
        // SAFETY: the class is registered and no creation data is passed.
        let window = unsafe {
            CreateWindowExW(
                style,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                area.x,
                area.y,
                i32::try_from(area.width).unwrap_or(i32::MAX),
                i32::try_from(area.height).unwrap_or(i32::MAX),
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        // SAFETY: the window was just created on this thread. Nothing is seen before the picture.
        let _was_visible = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(Self { window, area })
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: the window is owned by this value, which cannot leave its thread.
        let _destroyed = unsafe { DestroyWindow(self.window) };
    }
}

fn register_class() -> Result<()> {
    static IS_REGISTERED: OnceLock<bool> = OnceLock::new();
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let is_registered = *IS_REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: module.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: `class` is fully initialised and its strings are static.
        unsafe { RegisterClassW(&raw const class) != 0 }
    });
    is_registered.then_some(()).ok_or_else(last_error)
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
