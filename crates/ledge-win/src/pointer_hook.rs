//! Takes the buttons of the mouse while the Windows key is down, to move windows from any point.
//!
//! Windows sends no click to this hook while an elevated window is in front.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{VK_LWIN, VK_RWIN},
            WindowsAndMessaging::{
                CallNextHookEx, HC_ACTION, HHOOK, SetWindowsHookExW, WH_MOUSE_LL, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
            },
        },
    },
    core::Owned,
};

use crate::{
    Result,
    hook_thread::HookThread,
    keyboard::{is_down, use_windows_key},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripEvent {
    /// The button went down with the Windows key.
    Taken(GripButton),
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowsKey {
    Down,
    Up,
}

type Callback = Rc<dyn Fn(GripEvent)>;

thread_local! {
    static STATE: RefCell<Option<(Grip, Callback)>> = const { RefCell::new(None) };
}

/// Takes the clicks made with the Windows key until it is dropped.
#[must_use = "the clicks are no longer taken once this is dropped"]
pub struct PointerHook(HookThread);

impl PointerHook {
    /// Calls `callback` from a thread of its own for each event. It must return at once: the mouse
    /// waits for it, and Windows removes a hook that is too slow.
    ///
    /// # Errors
    /// Fails when Windows refuses the hook.
    pub fn install(callback: impl Fn(GripEvent) + Send + 'static) -> Result<Self> {
        let prepare = move || STATE.set(Some((Grip::default(), Rc::new(callback))));
        HookThread::start("mouse", install_hook, prepare).map(Self)
    }

    /// Installs the hook again. Windows removes a hook that was once too slow and tells nobody.
    pub fn renew(&self) {
        self.0.renew();
    }
}

/// Keeps Start closed when the Windows key, which held a window, comes up.
pub fn keep_start_closed() {
    use_windows_key();
}

fn install_hook() -> windows::core::Result<Owned<HHOOK>> {
    // SAFETY: `on_mouse` has the required signature and is never unloaded.
    let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) }?;
    // SAFETY: the hook was just installed and nothing else owns it.
    Ok(unsafe { Owned::new(hook) })
}

extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION.cast_signed()
        && let Some(click) = u32::try_from(wparam.0).ok().and_then(Click::of)
        && let Some((event, callback)) = take(click)
    {
        callback(event);
        return LRESULT(1);
    }
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// `None` for a click that belongs to the programs.
fn take(click: Click) -> Option<(GripEvent, Callback)> {
    let key = if is_down(VK_LWIN) || is_down(VK_RWIN) {
        WindowsKey::Down
    } else {
        WindowsKey::Up
    };
    // Released before the callback: Windows may call the hook again from there.
    STATE.with_borrow_mut(|state| {
        let (grip, callback) = state.as_mut()?;
        Some((grip.follow(click, key)?, Rc::clone(callback)))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    Down(GripButton),
    Up(GripButton),
}

impl Click {
    const fn of(message: u32) -> Option<Self> {
        Some(match message {
            WM_LBUTTONDOWN => Self::Down(GripButton::Left),
            WM_LBUTTONUP => Self::Up(GripButton::Left),
            WM_RBUTTONDOWN => Self::Down(GripButton::Right),
            WM_RBUTTONUP => Self::Up(GripButton::Right),
            _ => return None,
        })
    }
}

/// The button that Ledge took. Its release must be taken too, even when the key came up first.
#[derive(Default)]
struct Grip(Option<GripButton>);

impl Grip {
    fn follow(&mut self, click: Click, key: WindowsKey) -> Option<GripEvent> {
        match click {
            // The release of this button was lost, for example under an elevated window.
            Click::Down(button) if self.0 == Some(button) && key == WindowsKey::Up => {
                self.0 = None;
                None
            }
            Click::Down(button)
                if key == WindowsKey::Down && self.0.is_none_or(|held| held == button) =>
            {
                self.0 = Some(button);
                Some(GripEvent::Taken(button))
            }
            Click::Up(button) if self.0 == Some(button) => {
                self.0 = None;
                Some(GripEvent::Released)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Click::{Down, Up},
        GripButton::{Left, Right},
        *,
    };

    #[test]
    fn a_click_is_taken_only_with_the_windows_key() {
        let mut grip = Grip::default();
        assert_eq!(grip.follow(Down(Left), WindowsKey::Up), None);
        assert_eq!(grip.follow(Up(Left), WindowsKey::Up), None);
        let taken = grip.follow(Down(Left), WindowsKey::Down);
        assert_eq!(taken, Some(GripEvent::Taken(Left)));
        // The other button belongs to the programs meanwhile.
        assert_eq!(grip.follow(Down(Right), WindowsKey::Down), None);
        assert_eq!(grip.follow(Up(Right), WindowsKey::Down), None);
        // The key may come up first.
        assert_eq!(
            grip.follow(Up(Left), WindowsKey::Up),
            Some(GripEvent::Released)
        );
        assert_eq!(grip.follow(Up(Left), WindowsKey::Down), None);
    }

    #[test]
    fn a_click_after_a_lost_release_reaches_the_programs() {
        let mut grip = Grip::default();
        grip.follow(Down(Right), WindowsKey::Down);
        assert_eq!(grip.follow(Down(Right), WindowsKey::Up), None);
        assert_eq!(grip.follow(Up(Right), WindowsKey::Up), None);
    }

    #[test]
    fn only_the_two_buttons_count() {
        const WM_MOUSEMOVE: u32 = 0x0200;
        assert_eq!(Click::of(WM_MOUSEMOVE), None);
        assert_eq!(Click::of(WM_RBUTTONUP), Some(Up(Right)));
    }
}
