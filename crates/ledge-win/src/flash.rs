//! Tells which windows ask for attention.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow,
            HSHELL_HIGHBIT, HSHELL_REDRAW, RegisterClassW, RegisterShellHookWindow,
            RegisterWindowMessageW, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use crate::{Result, interop::last_error, windows_list::WindowId};

const WINDOW_CLASS: PCWSTR = w!("Ledge.Flash");
/// `HSHELL_FLASH`, which the headers define with these two.
const FLASH: u32 = HSHELL_REDRAW | HSHELL_HIGHBIT;

type Callback = Rc<dyn Fn(WindowId)>;

struct Listener {
    message: u32,
    callback: Callback,
}

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

/// Reports until it is dropped.
#[must_use = "flashing windows are no longer reported once this is dropped"]
pub struct FlashWatcher(HWND);

/// Calls `callback` on this thread, from its message loop, each time a window flashes. Start one
/// watcher per thread.
///
/// # Errors
/// Fails when Windows refuses the subscription.
pub fn watch(callback: impl Fn(WindowId) + 'static) -> Result<FlashWatcher> {
    // SAFETY: the name is a static null-terminated string.
    let message = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    if message == 0 {
        return Err(last_error());
    }
    let watcher = FlashWatcher(create_window()?);
    LISTENER.set(Some(Listener {
        message,
        callback: Rc::new(callback),
    }));
    // SAFETY: the window is live and belongs to this thread.
    if !unsafe { RegisterShellHookWindow(watcher.0) }.as_bool() {
        return Err(last_error());
    }
    Ok(watcher)
}

impl Drop for FlashWatcher {
    fn drop(&mut self) {
        LISTENER.set(None);
        // SAFETY: the window is live and owned by this value.
        let _deregistered = unsafe { DeregisterShellHookWindow(self.0) };
        // SAFETY: the window was created on this thread, which this value cannot leave.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}

fn create_window() -> Result<HWND> {
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_procedure),
        hInstance: module.into(),
        lpszClassName: WINDOW_CLASS,
        ..Default::default()
    };
    // It fails when the class is already registered, and then the window is still created.
    // SAFETY: `class` is fully initialised and its strings are static.
    let _class = unsafe { RegisterClassW(&raw const class) };
    // SAFETY: the class is registered and no creation data is passed.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WINDOW_CLASS,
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
    Ok(window)
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let is_flash = u32::try_from(wparam.0) == Ok(FLASH);
    if let Some(callback) = callback_for(message).filter(|_| is_flash) {
        callback(WindowId::from_message(lparam));
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Returns a clone, so that the callback itself may stop the watcher.
fn callback_for(message: u32) -> Option<Callback> {
    LISTENER.with_borrow(|listener| {
        listener
            .as_ref()
            .filter(|listener| listener.message == message)
            .map(|listener| Rc::clone(&listener.callback))
    })
}
