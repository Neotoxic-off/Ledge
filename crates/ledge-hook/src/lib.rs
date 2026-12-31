//! The small part of Ledge that Windows loads into Explorer.
//!
//! It tells Ledge that a folder view is about to show its right-click menu, and lets Explorer show
//! its own when Ledge does not answer. It starts no thread, keeps no file open and never panics.

mod folder_view;
pub mod protocol;

use std::ptr;

use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_APPS, VK_F10},
        WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, MSG, WM_KEYDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
        },
    },
};

/// Sees each message that a hooked thread of Explorer takes from its queue (`WH_GETMESSAGE`).
#[unsafe(no_mangle)]
pub extern "system" fn ledge_folder_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION.cast_signed() {
        folder_view::release_unused();
        let message = ptr::with_exposed_provenance::<MSG>(lparam.0.cast_unsigned());
        // SAFETY: Windows passes a pointer to a message that lives until this procedure returns.
        if let Some(message) = unsafe { message.as_ref() }
            && precedes_a_menu(message)
        {
            folder_view::arm(message.hwnd);
        }
    }
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The right button, the menu key and Shift+F10 open the menu once they are released.
fn precedes_a_menu(message: &MSG) -> bool {
    match message.message {
        WM_RBUTTONDOWN => true,
        WM_KEYDOWN | WM_SYSKEYDOWN => u16::try_from(message.wParam.0)
            .is_ok_and(|code| matches!(VIRTUAL_KEY(code), VK_APPS | VK_F10)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{WM_MOUSEMOVE, WM_RBUTTONUP};

    use super::*;

    #[test]
    fn only_the_start_of_a_menu_request_is_noticed() {
        let cases = [
            (WM_RBUTTONDOWN, 0, true),
            (WM_KEYDOWN, VK_APPS.0, true),
            (WM_SYSKEYDOWN, VK_F10.0, true),
            (WM_KEYDOWN, 0x41, false),
            (WM_MOUSEMOVE, VK_APPS.0, false),
            (WM_RBUTTONUP, 0, false),
        ];
        for (message, key, expected) in cases {
            let message = MSG {
                message,
                wParam: WPARAM(usize::from(key)),
                ..Default::default()
            };
            assert_eq!(precedes_a_menu(&message), expected, "{message:?}");
        }
    }
}
