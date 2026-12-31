//! The thread of a low-level hook. Windows calls such a hook from the message loop of the thread
//! that installed it, so that a busy interface never holds the keyboard or the mouse back.

use std::{
    sync::mpsc::{self, Sender},
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, HHOOK, MSG, PM_NOREMOVE, PeekMessageW,
            PostThreadMessageW, WM_APP, WM_QUIT,
        },
    },
    core::Owned,
};

use crate::{Error, Result};

/// Asks the thread to install its hook again.
const WM_RENEW: u32 = WM_APP;

type Install = fn() -> windows::core::Result<Owned<HHOOK>>;

/// Serves a hook until it is dropped.
pub(crate) struct HookThread {
    name: &'static str,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl HookThread {
    /// `prepare` runs on the thread, before the hook exists.
    pub(crate) fn start(
        name: &'static str,
        install: Install,
        prepare: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || {
            prepare();
            run(name, install, &ready);
        });
        let thread_id = started.recv().map_err(|_| Error::ThreadStopped(name))??;
        Ok(Self {
            name,
            thread_id,
            thread: Some(thread),
        })
    }

    /// Installs the hook again, without missing an event in between. Windows removes a hook that
    /// was once too slow and tells nobody, so this must be called from time to time.
    pub(crate) fn renew(&self) {
        self.post(WM_RENEW);
    }

    /// Returns false when the thread does not hear it.
    fn post(&self, message: u32) -> bool {
        // SAFETY: neither message carries a pointer; the thread has a message queue.
        let asked = unsafe { PostThreadMessageW(self.thread_id, message, WPARAM(0), LPARAM(0)) };
        if let Err(error) = &asked {
            eprintln!("ledge: cannot reach the {} thread: {error}", self.name);
        }
        asked.is_ok()
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        if !self.post(WM_QUIT) {
            return;
        }
        if let Some(Err(_)) = self.thread.take().map(JoinHandle::join) {
            eprintln!("ledge: the {} thread had stopped on an error", self.name);
        }
    }
}

/// Installs the hook, tells `ready`, then serves the hook until it is asked to quit.
fn run(name: &str, install: Install, ready: &Sender<windows::core::Result<u32>>) {
    let mut message = MSG::default();
    // Creates the message queue before another thread can post to it.
    // SAFETY: `message` outlives the call, which only writes to it.
    let _pending = unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE) };
    let (mut hook, thread_id) = match install() {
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
            match install() {
                Ok(renewed) => hook = renewed,
                Err(error) => eprintln!("ledge: cannot renew the {name} hook: {error}"),
            }
            continue;
        }
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe { DispatchMessageW(&raw const message) };
    }
    drop(hook);
}
