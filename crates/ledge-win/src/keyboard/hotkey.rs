//! Shortcuts registered with Windows. They also work in front of elevated windows.

use std::{cell::RefCell, rc::Rc, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
            WindowsAndMessaging::{DefWindowProcW, RegisterClassW, WM_HOTKEY, WNDCLASSW},
        },
    },
    core::{PCWSTR, w},
};

use super::Combination;
use crate::{Result, message_window::MessageWindow};

const WINDOW_CLASS: PCWSTR = w!("Ledge.HotKey");
/// Each window has a single shortcut.
const HOT_KEY_ID: i32 = 1;

type Callback = Rc<dyn Fn()>;

thread_local! {
    static CALLBACKS: RefCell<Vec<(HWND, Callback)>> = const { RefCell::new(Vec::new()) };
}

/// A shortcut that works until it is dropped.
#[must_use = "the shortcut stops working once this is dropped"]
pub struct HotKey {
    window: MessageWindow,
}

impl HotKey {
    /// Calls `callback` on this thread, from its message loop, each time the user presses
    /// `combination`.
    ///
    /// # Errors
    /// Fails when Windows or another program already uses the combination.
    pub fn register(combination: Combination, callback: impl Fn() + 'static) -> Result<Self> {
        register_class()?;
        let window = MessageWindow::create(WINDOW_CLASS)?;
        // SAFETY: the window belongs to this thread.
        unsafe {
            RegisterHotKey(
                Some(window.handle()),
                HOT_KEY_ID,
                combination.modifiers.flags() | MOD_NOREPEAT,
                combination.key.0,
            )
        }?;
        let callback: Callback = Rc::new(callback);
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.push((window.handle(), callback)));
        Ok(Self { window })
    }
}

impl Drop for HotKey {
    fn drop(&mut self) {
        let window = self.window.handle();
        // SAFETY: the shortcut was registered by this thread for this window.
        let _unregistered = unsafe { UnregisterHotKey(Some(window), HOT_KEY_ID) };
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.retain(|(owner, _)| *owner != window));
    }
}

fn register_class() -> Result<()> {
    static REGISTERED: OnceLock<windows::core::Result<()>> = OnceLock::new();
    REGISTERED
        .get_or_init(|| {
            // SAFETY: a null name returns this executable's module.
            let module = unsafe { GetModuleHandleW(None) }?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_procedure),
                hInstance: module.into(),
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            // SAFETY: `class` is fully initialised and its strings are static.
            match unsafe { RegisterClassW(&raw const class) } {
                0 => Err(windows::core::Error::from_thread()),
                _ => Ok(()),
            }
        })
        .clone()?;
    Ok(())
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != WM_HOTKEY {
        // SAFETY: forwards the arguments Windows gave us.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // The callback is cloned out, so that it may register or drop a shortcut.
    let callback = CALLBACKS.with_borrow(|callbacks| {
        callbacks
            .iter()
            .find(|(owner, _)| *owner == window)
            .map(|(_, callback)| Rc::clone(callback))
    });
    if let Some(callback) = callback {
        callback();
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows::Win32::UI::{Input::KeyboardAndMouse::VK_F23, WindowsAndMessaging::PostMessageW};

    use super::{
        super::{Key, Modifiers},
        *,
    };
    use crate::windows_list::test_window::pump_until;

    #[test]
    fn shortcut_calls_back_and_is_free_again_after_drop() -> Result<()> {
        // No keyboard has F23, so the user does not lose a shortcut meanwhile.
        let combination = Combination {
            modifiers: Modifiers::CONTROL | Modifiers::SHIFT,
            key: Key(VK_F23.0.into()),
        };
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let hot_key = HotKey::register(combination, move || counter.set(counter.get() + 1))?;
        assert!(HotKey::register(combination, || {}).is_err());

        let (window, id) = (hot_key.window.handle(), WPARAM(1));
        // SAFETY: the message carries no pointer.
        unsafe { PostMessageW(Some(window), WM_HOTKEY, id, LPARAM(0)) }?;
        assert!(pump_until(|| calls.get() == 1));
        drop(hot_key);
        assert_eq!(Rc::strong_count(&calls), 1);
        drop(HotKey::register(combination, || {})?);
        Ok(())
    }
}
