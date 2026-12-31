//! The hidden window that programs take for the taskbar buttons.
//!
//! `ITaskbarList3` runs in the program that uses it. It finds the first taskbar, reads there which
//! window holds the buttons, and sends each call to it as a plain message. This is not documented, but
//! several replacement taskbars rely on it. A taskbar without that property makes the interface fail,
//! and some programs then stop at their start: the hidden taskbar of Ledge must always have it.
//!
//! Every message goes on to Explorer, whose own property is never changed. A program keeps the window
//! that it found while that window lives, so one that was there before Ledge still speaks to Explorer.

use std::{
    cell::Cell,
    ptr,
    sync::OnceLock,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, PostMessageW, RegisterClassW, RegisterWindowMessageW,
            RemovePropW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetPropW, WINDOW_EX_STYLE, WM_APP,
            WM_USER, WNDCLASSW, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use super::{
    TrayPresence,
    lent::{self, Lent},
    place::is_alive,
    sign::{self, Request},
    window::{copy_icon, shared},
};
use crate::{
    Result,
    taskbar::{self, TASK_BAND},
    windows_list::WindowId,
};

const CLASS: PCWSTR = w!("Ledge.TaskBand");
const PROGRESS_VALUE: u32 = WM_USER + 64;
const PROGRESS_STATE: u32 = WM_USER + 65;
const BADGE: u32 = WM_USER + 79;
const BADGE_MEANING: u32 = WM_USER + 85;
/// The last parameter of these is memory lent to the owner of this window: buttons of a preview, their
/// change, their pictures, a tooltip, a cut-out and the words of a badge.
const WITH_MEMORY: [u32; 6] = [
    WM_USER + 76,
    WM_USER + 77,
    WM_USER + 78,
    WM_USER + 80,
    WM_USER + 81,
    BADGE_MEANING,
];
const LONGEST_MEANING: usize = 256;
/// How long a program may wait for Explorer.
const FORWARD_LIMIT_MS: u32 = 500;
/// How long no program waits for an Explorer that did not answer in time.
const REST: Duration = Duration::from_secs(5);

thread_local! {
    static RESTS_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Creates the window and names it on `tray`, which owns it and destroys it.
pub(super) fn open(tray: HWND) -> Result<()> {
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_procedure),
        hInstance: module.into(),
        lpszClassName: CLASS,
        ..Default::default()
    };
    // It fails when the class is already registered, and then the window is still created.
    // SAFETY: `class` is fully initialised and its strings are static.
    let _class = unsafe { RegisterClassW(&raw const class) };
    // Programs with fewer rights than Ledge are not let in: their messages would reach Explorer
    // with the rights of Ledge.
    // SAFETY: the class is registered, `tray` belongs to this thread and no creation data is passed.
    let band = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(tray),
            None,
            Some(module.into()),
            None,
        )
    }?;
    // SAFETY: the name is static, and `close` removes the property before `tray` goes.
    unsafe { SetPropW(tray, TASK_BAND, Some(HANDLE(band.0))) }?;
    Ok(())
}

pub(super) fn close(tray: HWND) {
    // SAFETY: `tray` belongs to this thread; the value is a window, which owns no memory.
    let _band = unsafe { RemovePropW(tray, TASK_BAND) };
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        _ if WITH_MEMORY.contains(&message) && lparam.0 != 0 => {
            receive_memory(message, wparam, lparam)
        }
        WM_USER..WM_APP => {
            if let Some(request) = request_of(message, lparam) {
                record(wparam, request);
            }
            let answer = send(message, wparam, lparam);
            // An icon would be gone when Explorer reads the message.
            if answer.is_none() && message != BADGE {
                post(message, wparam, lparam);
            }
            answer.unwrap_or_default()
        }
        // Tabs that come, go and take the focus.
        _ if message == shell_message() => send(message, wparam, lparam).unwrap_or_default(),
        // SAFETY: forwards the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn shell_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: the name is a static null-terminated string.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) })
}

fn request_of(message: u32, lparam: LPARAM) -> Option<Request> {
    let value = lparam.0.cast_unsigned();
    match message {
        PROGRESS_VALUE => Some(Request::Value(value)),
        PROGRESS_STATE => Some(Request::State(value)),
        // The program may destroy its icon as soon as it has its answer: the pixels are copied now.
        // Only 32 bits of the handle of an icon count.
        BADGE => Some(Request::Badge(
            u32::try_from(value & 0xFFFF_FFFF).ok().and_then(copy_icon),
        )),
        // Without memory: no words.
        BADGE_MEANING => Some(Request::Meaning(String::new())),
        _ => None,
    }
}

fn receive_memory(message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handle = HANDLE(ptr::with_exposed_provenance_mut(lparam.0.cast_unsigned()));
    // The number alone could name something else in Explorer: what cannot be read is not handed on.
    let Some(content) = lent::read(handle) else {
        return LRESULT(0);
    };
    if message == BADGE_MEANING {
        let meaning = lent::text_of(&content, LONGEST_MEANING);
        record(wparam, Request::Meaning(meaning));
    }
    let copy = taskbar::explorer_process().and_then(|process| Lent::to(process, &content));
    let Some(copy) = copy else {
        return LRESULT(0);
    };
    let value = LPARAM(copy.handle.0.expose_provenance().cast_signed());
    if let Some(answer) = send(message, wparam, value) {
        copy.take_back();
        return answer;
    }
    // Without an answer the copy is left to Explorer, which may read it later.
    LRESULT(0)
}

fn record(window: WPARAM, request: Request) {
    let window = WindowId::from_message(LPARAM(window.0.cast_signed()));
    let Some(shared) = shared().filter(|_| is_alive(window)) else {
        return;
    };
    let mut state = shared.lock();
    let is_new =
        state.presence == TrayPresence::Listening && sign::apply(&mut state.signs, window, request);
    drop(state);
    if is_new {
        (shared.on_change)();
    }
}

/// Hands a message to Explorer and returns its answer. `None` when it gives none in time, and at once
/// for a while after that: a program that tells each step of its work must not wait at each step.
fn send(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if RESTS_UNTIL
        .get()
        .is_some_and(|until| Instant::now() < until)
    {
        return None;
    }
    let explorer = taskbar::task_band()?;
    let mut answer = 0;
    // SAFETY: the arguments are numbers, or handles that live until this message is answered.
    let is_answered = unsafe {
        SendMessageTimeoutW(
            explorer,
            message,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG,
            FORWARD_LIMIT_MS,
            Some(&raw mut answer),
        )
    }
    .0 != 0;
    RESTS_UNTIL.set((!is_answered).then(|| Instant::now() + REST));
    is_answered.then(|| LRESULT(answer.cast_signed()))
}

/// Explorer reads it when it can.
fn post(message: u32, wparam: WPARAM, lparam: LPARAM) {
    if let Some(explorer) = taskbar::task_band() {
        // SAFETY: the arguments are only numbers.
        let _posted = unsafe { PostMessageW(Some(explorer), message, wparam, lparam) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_messages_about_signs_are_understood() {
        let request = |message, value| request_of(WM_USER + message, LPARAM(value));
        assert_eq!(request(64, 9), Some(Request::Value(9)));
        assert_eq!(request(65, 4), Some(Request::State(4)));
        assert_eq!(request(79, 0), Some(Request::Badge(None)));
        assert_eq!(request(85, 0), Some(Request::Meaning(String::new())));
        assert_eq!(request(67, 1), None);
    }
}
