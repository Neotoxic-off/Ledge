//! Receives the requests of the hook. They come from another process: nothing in them is trusted.

use std::{cell::RefCell, ptr, rc::Rc, slice, sync::OnceLock};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW,
        SystemInformation::GetTickCount,
    },
    UI::WindowsAndMessaging::{
        DefWindowProcW, GA_ROOT, GetAncestor, PostMessageW, RegisterClassW, WM_CONTEXTMENU,
        WM_COPYDATA, WNDCLASSW,
    },
};

use ledge_hook::protocol::{
    ACCEPTED, HOST_CLASS, MenuRequest, MenuTrigger, REQUEST_SIZE, REQUEST_TAG,
};

use super::hook::{is_explorer, is_folder_view, owner_of};
use crate::{
    Result, interop::last_error, message_window::MessageWindow, process::ProcessId,
    windows_list::WindowId,
};

/// A right-click in a folder of Explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderMenuRequest {
    /// The part of the window that shows the files.
    pub view: WindowId,
    /// The whole window, or the desktop.
    pub window: WindowId,
    pub trigger: MenuTrigger,
}

type Callback = Rc<dyn Fn(FolderMenuRequest)>;

thread_local! {
    static CALLBACK: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

/// While it lives, the hook asks Ledge for the menus of Explorer. One at a time per thread.
#[must_use = "Explorer shows its own menus once this is dropped"]
pub struct MenuHost {
    _window: MessageWindow,
}

impl MenuHost {
    /// Calls `callback` on this thread, from its message loop. Explorer waits meanwhile: the
    /// callback must only note the request.
    ///
    /// # Errors
    /// Fails when Windows cannot create the window that receives the requests.
    pub fn open(callback: impl Fn(FolderMenuRequest) + 'static) -> Result<Self> {
        register_class()?;
        let window = MessageWindow::create(HOST_CLASS)?;
        CALLBACK.set(Some(Rc::new(callback)));
        Ok(Self { _window: window })
    }
}

impl Drop for MenuHost {
    fn drop(&mut self) {
        CALLBACK.set(None);
    }
}

/// Lets Explorer show its own menu for this request.
///
/// # Errors
/// Fails when the folder is closed.
pub fn show_original(request: FolderMenuRequest) -> Result<()> {
    let position = match request.trigger {
        MenuTrigger::Pointer { x, y } => pack(x, y),
        MenuTrigger::Keyboard => LPARAM(-1),
    };
    let view = request.view.handle();
    let origin = WPARAM(view.0.expose_provenance());
    // The hook only acts after a press, so this message goes straight to Explorer.
    // SAFETY: the message carries no pointer; a stale handle makes the call fail.
    unsafe { PostMessageW(Some(view), WM_CONTEXTMENU, origin, position) }?;
    Ok(())
}

/// Two signed 16-bit coordinates, as window messages carry them.
fn pack(x: i32, y: i32) -> LPARAM {
    let [x_low, x_high, ..] = x.to_le_bytes();
    let [y_low, y_high, ..] = y.to_le_bytes();
    let packed = u32::from_le_bytes([x_low, x_high, y_low, y_high]);
    LPARAM(isize::try_from(packed).unwrap_or(0))
}

fn register_class() -> Result<()> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let is_registered = *CLASS.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: module.into(),
            lpszClassName: HOST_CLASS,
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
    if message != WM_COPYDATA {
        // SAFETY: forwards the arguments Windows gave us.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    let request = read_request(lparam).and_then(check);
    let callback = CALLBACK.with_borrow(Clone::clone);
    match request.zip(callback) {
        Some((request, callback)) => {
            callback(request);
            LRESULT(ACCEPTED)
        }
        None => LRESULT(0),
    }
}

fn read_request(lparam: LPARAM) -> Option<MenuRequest> {
    let message = ptr::with_exposed_provenance::<COPYDATASTRUCT>(lparam.0.cast_unsigned());
    // SAFETY: Windows copies the structure of WM_COPYDATA into this process for the call.
    let message = unsafe { message.as_ref() }?;
    let is_ours = message.dwData == REQUEST_TAG
        && usize::try_from(message.cbData) == Ok(REQUEST_SIZE)
        && !message.lpData.is_null();
    if !is_ours {
        return None;
    }
    // SAFETY: Windows copied `cbData` bytes at this address, and that is `REQUEST_SIZE`.
    MenuRequest::decode(unsafe { slice::from_raw_parts(message.lpData.cast::<u8>(), REQUEST_SIZE) })
}

/// Accepts a recent request about a folder view of Explorer itself.
fn check(request: MenuRequest) -> Option<FolderMenuRequest> {
    // SAFETY: takes no argument and only reads.
    let now = unsafe { GetTickCount() };
    let view = HWND(ptr::with_exposed_provenance_mut(
        usize::try_from(request.view).ok()?,
    ));
    let (process, _) = owner_of(view);
    if !request.is_awaited(now) || !is_folder_view(view) || !is_explorer(ProcessId(process)) {
        return None;
    }
    // SAFETY: accepts any handle and only reads.
    let window = unsafe { GetAncestor(view, GA_ROOT) };
    Some(FolderMenuRequest {
        view: WindowId::from_handle(view),
        window: WindowId::from_handle(window),
        trigger: request.trigger,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_coordinates_keep_their_sign() {
        assert_eq!(pack(-16, 100), LPARAM(0x0064_FFF0));
    }

    #[test]
    fn a_request_about_another_window_is_refused() {
        // SAFETY: takes no argument and only reads.
        let sent_at = unsafe { GetTickCount() };
        let request = MenuRequest {
            view: 0,
            trigger: MenuTrigger::Keyboard,
            sent_at,
        };
        assert_eq!(check(request), None);
    }
}
