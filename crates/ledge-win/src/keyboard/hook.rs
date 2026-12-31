//! Takes the combinations that Windows or another program already uses.
//!
//! Windows sends no key to this hook while an elevated window is in front.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

use windows::{
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::{SystemInformation::GetTickCount64, Threading::GetCurrentThreadId},
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
                SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
                LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
                WH_KEYBOARD_LL, WM_APP, WM_QUIT,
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
use crate::{Error, Result};

/// A key code that no keyboard has and no program uses.
const UNASSIGNED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Marks the keys that Ledge sends, so that the hook ignores them.
pub(crate) const OWN_INPUT: usize = 0x4C45_4447;
/// Asks the thread to install its hook again.
const WM_RENEW: u32 = WM_APP;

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
pub struct KeyboardHook {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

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
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || {
            let state = State {
                interceptor: Interceptor::new(interception),
                callback: Rc::new(callback),
            };
            run(state, &ready);
        });
        let thread_id = started
            .recv()
            .map_err(|_| Error::ThreadStopped("keyboard"))??;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }

    /// Tells that the interface is alive. Without it the keys soon go back to the programs, so that a
    /// hung Ledge never takes the Windows key away.
    pub fn keep_alive(&self) {
        give_sign();
    }

    /// Installs the hook again, without missing a key in between. Windows removes a hook that was
    /// once too slow and tells nobody, so this must be called from time to time.
    pub fn renew(&self) {
        // SAFETY: WM_RENEW carries no pointer; the thread has a message queue.
        let asked = unsafe { PostThreadMessageW(self.thread_id, WM_RENEW, WPARAM(0), LPARAM(0)) };
        if let Err(error) = asked {
            eprintln!("ledge: cannot renew the shortcuts: {error}");
        }
    }
}

impl Drop for KeyboardHook {
    fn drop(&mut self) {
        // SAFETY: WM_QUIT carries no pointer; the thread has a message queue.
        let asked = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Err(error) = asked {
            eprintln!("ledge: cannot stop the keyboard thread: {error}");
            return;
        }
        if let Some(Err(_)) = self.thread.take().map(JoinHandle::join) {
            eprintln!("ledge: the keyboard thread had stopped on an error");
        }
    }
}

/// Installs the hook, tells `ready`, then serves the hook until it is asked to quit.
fn run(state: State, ready: &Sender<windows::core::Result<u32>>) {
    STATE.set(Some(state));
    let mut message = MSG::default();
    // Creates the message queue before another thread can post to it.
    // SAFETY: `message` outlives the call, which only writes to it.
    let _pending = unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE) };
    let (mut hook, thread_id) = match install_hook() {
        // SAFETY: takes no argument and only reads.
        Ok(hook) => (hook, unsafe { GetCurrentThreadId() }),
        Err(error) => {
            let _receiver_left = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(thread_id)).is_err() {
        return;
    }
    // SAFETY: `message` outlives the call, which only writes to it.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        if message.message == WM_RENEW && message.hwnd.is_invalid() {
            // The new hook is in place before the old one leaves.
            match install_hook() {
                Ok(renewed) => hook = renewed,
                Err(error) => eprintln!("ledge: cannot renew the shortcuts: {error}"),
            }
            continue;
        }
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe { DispatchMessageW(&raw const message) };
    }
    drop(hook);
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
    use std::time::Duration;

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
