//! Takes the place of a folder view for one right-click.
//!
//! The view is subclassed only between the press and the menu. Each subclass holds the DLL in
//! memory: when Ledge dies, Windows removes the hook, and the procedure must still exist.

use std::{cell::Cell, ffi::c_void, iter, mem::size_of_val};

use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
            },
            SystemInformation::GetTickCount,
        },
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
            Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowExW, GA_PARENT, GetAncestor, GetClassNameW,
                GetWindowThreadProcessId, HWND_MESSAGE, SMTO_ABORTIFHUNG, SMTO_BLOCK,
                SendMessageTimeoutW, WM_CONTEXTMENU, WM_COPYDATA, WM_NCDESTROY,
            },
        },
    },
    core::PCWSTR,
};

use crate::protocol::{
    ACCEPTED, ANSWER_TIMEOUT_MS, HOST_CLASS, MenuRequest, MenuTrigger, REQUEST_TAG,
};

const VIEW_CLASS: &str = "SHELLDLL_DefView";
/// The titles of the columns have their own menu.
const COLUMNS_CLASS: &str = "SysHeader32";
const SUBCLASS: usize = 0x4C44;
/// The view is the parent of the list, or its grandparent.
const MAX_DEPTH: usize = 4;

thread_local! {
    /// How many times this thread still holds the DLL without needing it.
    static UNUSED: Cell<u32> = const { Cell::new(0) };
}

/// Prepares the folder view that contains `window` to answer the next menu request.
pub fn arm(window: HWND) {
    let Some(view) = folder_view_of(window) else {
        return;
    };
    // SAFETY: only reads; without a subclass it returns false.
    let is_armed = unsafe { GetWindowSubclass(view, Some(on_message), SUBCLASS, None) }.as_bool();
    if is_armed || host().is_none() || own_module(0).is_none() {
        return;
    }
    // SAFETY: the DLL, held by the call above, outlives the subclass. Windows refuses the window
    // of another thread.
    let is_set = unsafe { SetWindowSubclass(view, Some(on_message), SUBCLASS, 0) }.as_bool();
    if !is_set {
        mark_unused();
    }
}

/// Gives back what finished subclasses held. Call it from the hook procedure only: Windows keeps
/// the DLL loaded while that procedure runs.
pub fn release_unused() {
    let count = UNUSED.replace(0);
    if count == 0 {
        return;
    }
    let Some(module) = own_module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT) else {
        return;
    };
    for _ in 0..count {
        // SAFETY: matches one call that held the DLL, and the hook itself still holds it.
        let _released = unsafe { FreeLibrary(module) };
    }
}

fn mark_unused() {
    UNUSED.set(UNUSED.get().saturating_add(1));
}

/// This DLL. Without flags, it stays loaded until a matching `FreeLibrary`.
fn own_module(flags: u32) -> Option<HMODULE> {
    let mut module = HMODULE::default();
    let address = PCWSTR((on_message as *const c_void).cast::<u16>());
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | flags;
    // SAFETY: with this flag the name is any address inside the module, and `module` outlives
    // the call.
    unsafe { GetModuleHandleExW(flags, address, &raw mut module) }.ok()?;
    Some(module)
}

extern "system" fn on_message(
    view: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass: usize,
    _data: usize,
) -> LRESULT {
    let forward = || {
        // SAFETY: forwards the arguments Windows gave us, from inside a subclass procedure.
        unsafe { DefSubclassProc(view, message, wparam, lparam) }
    };
    if !matches!(message, WM_CONTEXTMENU | WM_NCDESTROY) {
        return forward();
    }
    // SAFETY: called on the thread that owns the view.
    let _removed = unsafe { RemoveWindowSubclass(view, Some(on_message), SUBCLASS) };
    let answer = if message == WM_CONTEXTMENU && is_taken_by_ledge(view, wparam, lparam) {
        LRESULT(0)
    } else {
        forward()
    };
    // Last: a menu shown by `forward` runs the hook, which would release this very code.
    mark_unused();
    answer
}

fn is_taken_by_ledge(view: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
    let trigger = trigger_from(lparam);
    let clicked = HWND(std::ptr::with_exposed_provenance_mut(wparam.0));
    if has_class(clicked, COLUMNS_CLASS) || (trigger != MenuTrigger::Keyboard && is_shift_down()) {
        return false;
    }
    // SAFETY: takes no argument and only reads.
    let sent_at = unsafe { GetTickCount() };
    let request = MenuRequest {
        view: u64::try_from(view.0.expose_provenance()).unwrap_or(0),
        trigger,
        sent_at,
    };
    host().is_some_and(|host| send(host, view, request))
}

/// Returns true when Ledge shows the menu itself.
fn send(host: HWND, view: HWND, request: MenuRequest) -> bool {
    let mut process = 0_u32;
    // SAFETY: `process` outlives the call; a stale window leaves it at zero.
    unsafe { GetWindowThreadProcessId(host, Some(&raw mut process)) };
    // Explorer has just received the click, so only Explorer can pass the keyboard on. When it
    // fails, Ledge notices that it has no focus and asks for the original menu.
    // SAFETY: takes no pointer.
    let _allowed = unsafe { AllowSetForegroundWindow(process) };
    let mut bytes = request.encode();
    let message = COPYDATASTRUCT {
        dwData: REQUEST_TAG,
        cbData: u32::try_from(size_of_val(&bytes)).unwrap_or(0),
        lpData: bytes.as_mut_ptr().cast::<c_void>(),
    };
    let mut answer = 0_usize;
    // SAFETY: Windows copies `message` and its bytes, which outlive the call, and writes only to
    // `answer`.
    let is_answered = unsafe {
        SendMessageTimeoutW(
            host,
            WM_COPYDATA,
            WPARAM(view.0.expose_provenance()),
            LPARAM((&raw const message).expose_provenance().cast_signed()),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            ANSWER_TIMEOUT_MS,
            Some(&raw mut answer),
        )
    };
    is_answered.0 != 0 && answer.cast_signed() == ACCEPTED
}

/// The window of a running Ledge whose right-click menu is on.
fn host() -> Option<HWND> {
    // SAFETY: the class name is a static null-terminated string.
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, HOST_CLASS, PCWSTR::null()) }.ok()
}

fn folder_view_of(window: HWND) -> Option<HWND> {
    iter::successors(Some(window), |&child| {
        // SAFETY: accepts any handle and only reads.
        Some(unsafe { GetAncestor(child, GA_PARENT) }).filter(|parent| !parent.is_invalid())
    })
    .take(MAX_DEPTH)
    .find(|&candidate| has_class(candidate, VIEW_CLASS))
}

fn has_class(window: HWND, class: &str) -> bool {
    let mut buffer = [0_u16; 32];
    // SAFETY: the buffer outlives the call, which receives its length.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    let length = usize::try_from(length).unwrap_or(0);
    buffer
        .get(..length)
        .is_some_and(|name| name.iter().copied().eq(class.encode_utf16()))
}

fn is_shift_down() -> bool {
    // SAFETY: takes no pointer and only reads.
    unsafe { GetKeyState(i32::from(VK_SHIFT.0)) }.is_negative()
}

/// The keyboard sends -1 for both coordinates.
fn trigger_from(lparam: LPARAM) -> MenuTrigger {
    let [x_low, x_high, y_low, y_high, ..] = lparam.0.to_le_bytes();
    let position = (
        i16::from_le_bytes([x_low, x_high]),
        i16::from_le_bytes([y_low, y_high]),
    );
    match position {
        (-1, -1) => MenuTrigger::Keyboard,
        (x, y) => MenuTrigger::Pointer {
            x: x.into(),
            y: y.into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_keeps_its_sign_and_minus_one_is_the_keyboard() {
        let packed = isize::try_from((0x0064_u32 << 16) | 0xFFF0).unwrap_or(0);
        assert_eq!(
            trigger_from(LPARAM(packed)),
            MenuTrigger::Pointer { x: -16, y: 100 }
        );
        assert_eq!(trigger_from(LPARAM(-1)), MenuTrigger::Keyboard);
    }
}
