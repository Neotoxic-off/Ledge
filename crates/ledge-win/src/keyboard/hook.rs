//! Takes the combinations that Windows or another program already uses.
//!
//! Windows sends no key to this hook while an elevated window is in front.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use windows::{
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::SystemInformation::GetTickCount64,
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
                SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_UP, SetWindowsHookExW,
                WH_KEYBOARD_LL,
            },
        },
    },
    core::Owned,
};

use super::{
    Interception, Key, KeyboardEvent, Modifiers,
    interceptor::{Interceptor, Transition, Verdict},
    is_down,
};
use crate::{Result, hook_thread::HookThread};

/// A key code that no keyboard has and no program uses.
pub(crate) const UNASSIGNED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Marks the keys that Ledge sends, so that the hook ignores them.
pub(crate) const OWN_INPUT: usize = 0x4C45_4447;
/// The keys go to the programs when the interface has been silent for this long, in milliseconds.
const SILENCE_LIMIT: u64 = 6_000;
/// When the interface last said that it serves the keys, in milliseconds since the PC started.
static LAST_SIGN: AtomicU64 = AtomicU64::new(0);

type Callback = Rc<dyn Fn(KeyboardEvent)>;

struct State {
    interceptor: Interceptor,
    callback: Callback,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Takes the registered combinations until it is dropped.
#[must_use = "the combinations are no longer taken once this is dropped"]
pub struct KeyboardHook(HookThread);

impl KeyboardHook {
    /// Calls `callback` from a thread of its own for each event. It must return at once, without
    /// reading or writing anything: every key of the PC waits for it, and Windows removes a hook
    /// that is too slow.
    ///
    /// # Errors
    /// Fails when Windows refuses the hook.
    pub fn install(
        interception: Interception,
        callback: impl Fn(KeyboardEvent) + Send + 'static,
    ) -> Result<Self> {
        give_sign();
        let prepare = move || {
            STATE.set(Some(State {
                interceptor: Interceptor::new(interception),
                callback: Rc::new(callback),
            }));
        };
        HookThread::start("keyboard", install_hook, prepare).map(Self)
    }

    /// Tells that the interface is alive. Without it the keys soon go back to the programs, so that a
    /// hung Ledge never takes the Windows key away.
    pub fn keep_alive(&self) {
        give_sign();
    }

    /// Installs the hook again, without missing a key in between. Windows removes a hook that was
    /// once too slow and tells nobody, so this must be called from time to time.
    pub fn renew(&self) {
        self.0.renew();
    }
}

fn install_hook() -> windows::core::Result<Owned<HHOOK>> {
    // SAFETY: `on_key` has the required signature and is never unloaded.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) }?;
    // SAFETY: the hook was just installed and nothing else owns it.
    Ok(unsafe { Owned::new(hook) })
}

extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION.cast_signed() {
        let details =
            std::ptr::with_exposed_provenance::<KBDLLHOOKSTRUCT>(lparam.0.cast_unsigned());
        // SAFETY: with HC_ACTION, Windows passes a pointer valid during this call.
        let details = unsafe { &*details };
        if details.dwExtraInfo != OWN_INPUT && is_swallowed(details) {
            return LRESULT(1);
        }
    }
    // SAFETY: forwards the arguments Windows gave us.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn give_sign() {
    LAST_SIGN.store(milliseconds(), Ordering::Relaxed);
}

fn milliseconds() -> u64 {
    // SAFETY: takes no argument and only reads.
    unsafe { GetTickCount64() }
}

fn is_served() -> bool {
    milliseconds().saturating_sub(LAST_SIGN.load(Ordering::Relaxed)) < SILENCE_LIMIT
}

/// `None` while the interface is silent: the key goes to the programs.
fn decide(details: &KBDLLHOOKSTRUCT) -> Option<(Verdict, Callback)> {
    let transition = if details.flags.contains(LLKHF_UP) {
        Transition::Up
    } else {
        Transition::Down
    };
    STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        if !is_served() {
            state.interceptor.forget();
            return None;
        }
        let verdict = state.interceptor.decide_at(
            Key(details.vkCode),
            transition,
            held_modifiers(),
            Instant::now(),
        );
        Some((verdict, Rc::clone(&state.callback)))
    })
}

fn is_swallowed(details: &KBDLLHOOKSTRUCT) -> bool {
    // The state is no longer borrowed: Windows may call the hook again from here.
    let Some((verdict, callback)) = decide(details) else {
        return false;
    };
    match verdict {
        Verdict::Pass(event) => {
            if let Some(event) = event {
                callback(event);
            }
            false
        }
        Verdict::Hide(event) => {
            hide_lone_modifier();
            callback(event);
            false
        }
        Verdict::Swallow(event) => {
            if let Some(event) = event {
                hide_lone_modifier();
                callback(event);
            }
            true
        }
    }
}

fn held_modifiers() -> Modifiers {
    [
        (VK_MENU, Modifiers::ALT),
        (VK_CONTROL, Modifiers::CONTROL),
        (VK_SHIFT, Modifiers::SHIFT),
        (VK_LWIN, Modifiers::WINDOWS),
        (VK_RWIN, Modifiers::WINDOWS),
    ]
    .into_iter()
    .filter(|(key, _)| is_down(*key))
    .fold(Modifiers::NONE, |held, (_, modifier)| held | modifier)
}

/// Programs never see the swallowed key. Without another one, they would believe that Alt or Win
/// was pressed alone, and open their menu or the Start menu.
fn hide_lone_modifier() {
    let inputs = [
        unassigned_key(KEYBD_EVENT_FLAGS(0)),
        unassigned_key(KEYEVENTF_KEYUP),
    ];
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: both inputs are valid keyboard inputs and their size is given.
    unsafe { SendInput(&inputs, size) };
}

/// Tells the programs and Ledge that the Windows key which is down is not pressed alone: Start stays closed.
pub(crate) fn use_windows_key() {
    let mut inputs = [
        unassigned_key(KEYBD_EVENT_FLAGS(0)),
        unassigned_key(KEYEVENTF_KEYUP),
    ];
    for input in &mut inputs {
        // The keyboard hook of Ledge must see it too.
        input.Anonymous.ki.dwExtraInfo = 0;
    }
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: both inputs are valid keyboard inputs and their size is given.
    unsafe { SendInput(&inputs, size) };
}

fn unassigned_key(flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: UNASSIGNED_KEY,
                dwFlags: flags,
                dwExtraInfo: OWN_INPUT,
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use windows::Win32::UI::Input::KeyboardAndMouse::VK_F24;

    use super::{
        super::{AltTab, Combination, StartKey},
        *,
    };

    const ANSWER_TIME: Duration = Duration::from_secs(2);

    /// No keyboard has F24, so the user cannot press it meanwhile.
    fn press_f24() {
        for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
            let mut input = unassigned_key(flags);
            input.Anonymous.ki = KEYBDINPUT {
                wVk: VK_F24,
                dwFlags: flags,
                ..Default::default()
            };
            let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
            // SAFETY: the input is a valid keyboard input and its size is given.
            unsafe { SendInput(&[input], size) };
        }
    }

    #[test]
    fn registered_key_is_reported_once_and_the_hook_stops() -> Result<()> {
        let combination = Combination {
            modifiers: held_modifiers(),
            key: Key(VK_F24.0.into()),
        };
        let (sender, events) = mpsc::channel();
        let interception = Interception {
            combinations: vec![combination],
            alt_tab: AltTab::Windows,
            start_key: StartKey::Windows,
        };
        let hook = KeyboardHook::install(interception, move |event| {
            let _receiver_left = sender.send(event);
        })?;
        press_f24();
        let event = events.recv_timeout(ANSWER_TIME);
        assert_eq!(event, Ok(KeyboardEvent::Pressed(combination)));
        hook.renew();
        drop(hook);
        // The sender lives in the callback: it is gone with the thread.
        assert_eq!(events.recv(), Err(mpsc::RecvError));
        Ok(())
    }
}
