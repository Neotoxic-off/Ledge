//! Runs the hidden window on a thread of its own: programs wait for its answer.

use std::{
    cell::Cell,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::{
        Input::KeyboardAndMouse::GetDoubleClickTime,
        WindowsAndMessaging::{PostMessageW, WM_CLOSE},
    },
};

use super::{AppSigns, TrayButton, TrayIcon, TrayKey, TrayPresence, click, table::Table, window};
use crate::{Error, Result, windows_list::WindowId};

#[derive(Default)]
pub(super) struct State {
    pub table: Table,
    pub signs: AppSigns,
    pub presence: TrayPresence,
}

/// What both threads use.
pub(super) struct Shared {
    state: Mutex<State>,
    pub on_change: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Receives the icons until it is dropped.
#[must_use = "the icons are no longer received once this is dropped"]
pub struct TrayHost {
    shared: Arc<Shared>,
    window: WindowId,
    thread: Option<JoinHandle<()>>,
    last_click: Cell<Option<(TrayKey, Instant)>>,
}

impl TrayHost {
    /// Calls `on_change`, from a thread of its own, each time an icon changes.
    ///
    /// # Errors
    /// Fails when Windows refuses the thread or its window.
    pub fn start(on_change: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            on_change: Box::new(on_change),
        });
        let (sender, opened) = mpsc::channel();
        let own = Arc::clone(&shared);
        let thread = thread::spawn(move || {
            let window = window::open(&own);
            let is_open = window.is_ok();
            // The caller waits for it just below.
            let _is_heard = sender.send(window);
            if is_open {
                window::receive_messages();
            }
        });
        let window = opened.recv().map_err(|_| Error::ThreadStopped("tray"))??;
        Ok(Self {
            shared,
            window,
            thread: Some(thread),
            last_click: Cell::new(None),
        })
    }

    #[must_use]
    pub fn icons(&self) -> Vec<TrayIcon> {
        self.shared.lock().table.icons()
    }

    /// What programs show on their taskbar button. The same `Arc` while nothing changes.
    #[must_use]
    pub fn signs(&self) -> AppSigns {
        Arc::clone(&self.shared.lock().signs)
    }

    #[must_use]
    pub fn presence(&self) -> TrayPresence {
        self.shared.lock().presence
    }

    /// Hands a click to the program of an icon. Two left clicks in a short time become a double one.
    ///
    /// # Errors
    /// Fails when the program is gone.
    pub fn click(&self, key: TrayKey, button: TrayButton) -> Result<()> {
        let Some(target) = self.shared.lock().table.target(key) else {
            return Ok(());
        };
        click::send(target, self.with_double_clicks(key, button))
    }

    fn with_double_clicks(&self, key: TrayKey, button: TrayButton) -> TrayButton {
        if button != TrayButton::Left {
            self.last_click.set(None);
            return button;
        }
        // SAFETY: takes no argument.
        let limit = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        let is_second = self
            .last_click
            .get()
            .is_some_and(|(last, time)| last == key && time.elapsed() < limit);
        // A third click starts again from one.
        self.last_click
            .set((!is_second).then(|| (key, Instant::now())));
        if is_second {
            TrayButton::Double
        } else {
            button
        }
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        let window = Some(self.window.handle());
        // SAFETY: WM_CLOSE carries no pointer; a stale handle only makes the call fail.
        let closed = unsafe { PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let (Ok(()), Some(thread)) = (closed, self.thread.take()) {
            // It fails only when the thread panicked, which already told why.
            let _ended = thread.join();
        }
    }
}
