//! Tells Windows where the icon of a window is, when Windows itself minimises or restores it.
//!
//! Windows asks the programs registered with `RegisterShellHookWindow`. The taskbar of Explorer
//! answers the same question; which answer wins is not documented.

use std::{cell::RefCell, ptr, rc::Rc, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow,
            HSHELL_GETMINRECT, InSendMessage, RegisterClassW, RegisterShellHookWindow,
            RegisterWindowMessageW, SHELLHOOKINFO, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use crate::{Result, interop::last_error, surface::Bounds, windows_list::WindowId};

const CLASS: PCWSTR = w!("Ledge.IconPlaces");

type Callback = Rc<dyn Fn(WindowId) -> Option<Bounds>>;

thread_local! {
    static CALLBACK: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

/// Answers Windows until it is dropped. One at a time per thread.
#[must_use = "Windows is no longer answered once this is dropped"]
pub struct IconPlaces(HWND);

impl IconPlaces {
    /// `place_of` gives the place of the icon of a window, in real pixels of the screen.
    ///
    /// # Errors
    /// Fails when Windows cannot create or register the window that answers.
    pub fn publish(place_of: impl Fn(WindowId) -> Option<Bounds> + 'static) -> Result<Self> {
        register_class()?;
        // SAFETY: a null name returns this executable's module.
        let module = unsafe { GetModuleHandleW(None) }?;
        // SAFETY: the class is registered and no creation data is passed.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        let places = Self(window);
        // SAFETY: the window is live and owned by this thread.
        if !unsafe { RegisterShellHookWindow(window) }.as_bool() {
            return Err(last_error());
        }
        CALLBACK.set(Some(Rc::new(place_of)));
        Ok(places)
    }
}

impl Drop for IconPlaces {
    fn drop(&mut self) {
        CALLBACK.set(None);
        // SAFETY: the window is live; it may not be registered, which makes the call fail.
        let _removed = unsafe { DeregisterShellHookWindow(self.0) };
        // SAFETY: the window is owned by this value, which cannot leave its thread.
        let _destroyed = unsafe { DestroyWindow(self.0) };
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

fn shell_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: the name is a static null-terminated string.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) })
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let is_question =
        message == shell_message() && u32::try_from(wparam.0) == Ok(HSHELL_GETMINRECT);
    if is_question && answer(lparam).is_some() {
        return LRESULT(1);
    }
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Writes the place of the icon into the structure that Windows lends for the call.
fn answer(lparam: LPARAM) -> Option<()> {
    // Windows waits for the answer. A posted message is a forgery, with a meaningless pointer.
    // SAFETY: takes no argument and only reads.
    if !unsafe { InSendMessage() }.as_bool() {
        return None;
    }
    let question = ptr::with_exposed_provenance_mut::<SHELLHOOKINFO>(lparam.0.cast_unsigned());
    // SAFETY: Windows lends a valid structure for the time of the message.
    let question = unsafe { question.as_mut() }?;
    let callback = CALLBACK.with_borrow(Clone::clone)?;
    let place = short_edges(callback(WindowId::from_handle(question.hwnd))?);
    // Other replacement taskbars write four 16-bit numbers here, although the header of Windows
    // declares four of 32 bits.
    // SAFETY: the field is larger than what is written, and nothing else uses it meanwhile.
    unsafe { (&raw mut question.rc).cast::<[i16; 4]>().write(place) };
    Some(())
}

fn short_edges(place: Bounds) -> [i16; 4] {
    let limit = i32::from(i16::MAX);
    [
        place.x,
        place.y,
        place.x.saturating_add_unsigned(place.width),
        place.y.saturating_add_unsigned(place.height),
    ]
    .map(|edge| i16::try_from(edge.clamp(-limit, limit)).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_ordered_and_stay_in_range() {
        let place = Bounds {
            x: -1080,
            y: 40,
            width: 40,
            height: 100_000,
        };
        assert_eq!(short_edges(place), [-1080, 40, -1040, i16::MAX]);
    }
}
