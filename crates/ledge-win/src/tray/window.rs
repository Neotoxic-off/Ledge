//! The hidden window: remembers the icons that pass, and hands every message to Explorer.

use std::{
    cell::{Cell, RefCell},
    ptr, slice,
    sync::Arc,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::{
            ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
            DispatchMessageW, GetMessageW, HICON, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage,
            RegisterClassW, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
            SetTimer, WM_APP, WM_CLOSE, WM_COPYDATA, WM_DESTROY, WM_TIMER, WM_USER, WNDCLASSW,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use super::{
    TrayPresence, band,
    host::Shared,
    message::{self, Message},
    place::{announce, attend, is_own_announcement},
};
use crate::{
    Result,
    apps::{Icon, IconSize, icon_pixels},
    interop::last_error,
    taskbar,
    windows_list::WindowId,
};

/// The kind of a `WM_COPYDATA` that carries an icon.
const ICON_DATA: usize = 1;
const ATTEND_TIMER: usize = 1;
const ATTEND_PERIOD_MS: u32 = 1000;
/// How long Explorer may take to answer.
const FORWARD_LIMIT_MS: u32 = 2000;
/// Large enough for a 16 dip icon on a screen at 200%.
const ICON_SIZE: IconSize = IconSize(32);

thread_local! {
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub(super) fn open(shared: &Arc<Shared>) -> Result<WindowId> {
    // SAFETY: the name is a static null-terminated string.
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    SHARED.set(Some(Arc::clone(shared)));
    let window = create_window()?;
    // Before any program can find the window.
    band::open(window)?;
    // Programs from the Store run with fewer rights than Ledge, and may still have an icon.
    // SAFETY: the window belongs to this thread; no structure is passed.
    unsafe { ChangeWindowMessageFilterEx(window, WM_COPYDATA, MSGFLT_ALLOW, None) }?;
    // SAFETY: the window belongs to this thread; no callback pointer is passed.
    if unsafe { SetTimer(Some(window), ATTEND_TIMER, ATTEND_PERIOD_MS, None) } == 0 {
        return Err(last_error());
    }
    // Also when another bar is there: the timer tells when it leaves.
    attend(window, shared);
    if shared.lock().presence == TrayPresence::Listening {
        announce(TASKBAR_CREATED.get());
    }
    Ok(WindowId::from_handle(window))
}

fn create_window() -> Result<HWND> {
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_procedure),
        hInstance: module.into(),
        lpszClassName: taskbar::PRIMARY_CLASS,
        ..Default::default()
    };
    // It fails when the class is already registered, and then the window is still created.
    // SAFETY: `class` is fully initialised and its strings are static.
    let _class = unsafe { RegisterClassW(&raw const class) };
    // SAFETY: the class is registered and no creation data is passed.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            taskbar::PRIMARY_CLASS,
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

pub(super) fn receive_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` outlives the call. The result is -1 only for an invalid pointer or window.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: `message` was filled in by Windows.
        unsafe { DispatchMessageW(&raw const message) };
    }
    SHARED.set(None);
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COPYDATA => return receive_data(wparam, lparam),
        WM_TIMER if wparam.0 == ATTEND_TIMER => keep_place(window, TrayPresence::OtherBar),
        WM_CLOSE => {
            band::close(window);
            // SAFETY: called on the thread that created `window`.
            let _destroyed = unsafe { DestroyWindow(window) };
        }
        // SAFETY: posts WM_QUIT to this thread's own queue.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        WM_USER..WM_APP => post_to_explorer(message, wparam, lparam),
        _ if message == TASKBAR_CREATED.get() && !is_own_announcement(wparam) => {
            // Explorer started again: go back in front of it and ask for the icons once more.
            keep_place(window, TrayPresence::Listening);
        }
        // SAFETY: forwards the arguments Windows gave us.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn receive_data(sender: WPARAM, lparam: LPARAM) -> LRESULT {
    let data = ptr::with_exposed_provenance::<COPYDATASTRUCT>(lparam.0.cast_unsigned());
    // SAFETY: Windows keeps the structure alive and readable while this message is handled.
    let is_known = unsafe { data.as_ref() }
        .filter(|data| data.dwData == ICON_DATA)
        .and_then(|data| message::parse(bytes_of(data)))
        .is_some_and(record);
    let answer = forward(sender, lparam);
    // Explorer refuses to add twice an icon that it already has, but the program needs a yes.
    if is_known { LRESULT(1) } else { answer }
}

fn bytes_of(data: &COPYDATASTRUCT) -> &[u8] {
    let length = usize::try_from(data.cbData).unwrap_or(0);
    if data.lpData.is_null() {
        return &[];
    }
    // SAFETY: Windows copied `cbData` bytes for this message, and they live as long as `data`.
    unsafe { slice::from_raw_parts(data.lpData.cast::<u8>(), length) }
}

/// Returns false when nothing was recorded.
fn record(message: Message) -> bool {
    // The program may destroy its icon as soon as it has its answer: the pixels are copied now.
    let picture = message.icon.and_then(copy_icon);
    let Some(shared) = shared() else {
        return false;
    };
    let mut state = shared.lock();
    let is_known = state.presence == TrayPresence::Listening && state.table.apply(message, picture);
    drop(state);
    if is_known {
        (shared.on_change)();
    }
    is_known
}

pub(super) fn copy_icon(handle: u32) -> Option<Icon> {
    let handle = HICON(ptr::with_exposed_provenance_mut(
        usize::try_from(handle).ok()?,
    ));
    (!handle.is_invalid())
        .then(|| icon_pixels(handle, ICON_SIZE).ok())
        .flatten()
}

/// Hands the message to Explorer and returns its answer.
fn forward(sender: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(explorer) = taskbar::primary() else {
        return LRESULT(0);
    };
    let mut answer = 0;
    // SAFETY: the structure that `lparam` names lives until this message is answered, which is after
    // this call; Windows copies its content for Explorer.
    unsafe {
        SendMessageTimeoutW(
            explorer,
            WM_COPYDATA,
            sender,
            lparam,
            SMTO_ABORTIFHUNG,
            FORWARD_LIMIT_MS,
            Some(&raw mut answer),
        )
    };
    LRESULT(answer.cast_signed())
}

fn post_to_explorer(message: u32, wparam: WPARAM, lparam: LPARAM) {
    if let Some(explorer) = taskbar::primary() {
        // SAFETY: messages of this range never carry a pointer between processes.
        let _posted = unsafe { PostMessageW(Some(explorer), message, wparam, lparam) };
    }
}

/// Takes the place back when needed. The icons are asked for again when the presence was `before`
/// and Ledge listens now.
fn keep_place(window: HWND, before: TrayPresence) {
    let Some(shared) = shared() else {
        return;
    };
    let was_there = shared.lock().presence == before;
    attend(window, &shared);
    if was_there && shared.lock().presence == TrayPresence::Listening {
        announce(TASKBAR_CREATED.get());
    }
}

pub(super) fn shared() -> Option<Arc<Shared>> {
    SHARED.with_borrow(Clone::clone)
}
