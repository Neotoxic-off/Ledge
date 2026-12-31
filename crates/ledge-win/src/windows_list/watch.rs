//! Tells when the list of windows changes.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            WindowsAndMessaging::{
                CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
                EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
                EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART,
                GA_ROOT, GetAncestor, GetWindowThreadProcessId, OBJID_WINDOW,
                WINEVENT_OUTOFCONTEXT,
            },
        },
    },
    core::Owned,
};

use super::WindowId;
use crate::{Result, interop::last_error};

/// The first and last event of each watched range.
const WATCHED_EVENTS: [(u32, u32); 6] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowChange {
    Appeared(WindowId),
    /// Closed or hidden. It may name a window that was never listed.
    Vanished(WindowId),
    Focused(WindowId),
    Renamed(WindowId),
    Minimised(WindowId),
    Restored(WindowId),
    /// The user starts dragging or resizing the window.
    MoveStarted(WindowId),
    /// The user finished dragging or resizing the window.
    Moved(WindowId),
    /// The place or the size has just changed, for any reason. Only `watch_moves` reports it.
    Displaced(WindowId),
}

type Callback = Rc<dyn Fn(WindowChange)>;

thread_local! {
    /// The hooks of this thread. Windows gives its callback the hook, but no data of ours.
    static CALLBACKS: RefCell<Vec<(HWINEVENTHOOK, Callback)>> = const { RefCell::new(Vec::new()) };
}

/// Reports changes until it is dropped.
#[must_use = "changes are no longer reported once this is dropped"]
pub struct WindowWatcher {
    hooks: Vec<Owned<HWINEVENTHOOK>>,
}

/// Calls `callback` on this thread, from its message loop, each time a window changes.
///
/// # Errors
/// Fails when Windows refuses the hooks.
pub fn watch(callback: impl Fn(WindowChange) + 'static) -> Result<WindowWatcher> {
    let callback: Callback = Rc::new(callback);
    let mut watcher = WindowWatcher { hooks: Vec::new() };
    for (first, last) in WATCHED_EVENTS {
        let hook = install(first, last, 0)?;
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.push((*hook, Rc::clone(&callback))));
        watcher.hooks.push(hook);
    }
    Ok(watcher)
}

/// Reports each change of place or size of the windows that belong to the thread of `window`, while
/// it happens.
pub(crate) fn watch_moves(
    window: WindowId,
    callback: impl Fn(WindowChange) + 'static,
) -> Result<WindowWatcher> {
    // SAFETY: accepts any handle; no process id is asked for.
    let thread = unsafe { GetWindowThreadProcessId(window.handle(), None) };
    let moved = EVENT_OBJECT_LOCATIONCHANGE;
    let hook = install(moved, moved, thread)?;
    CALLBACKS.with_borrow_mut(|callbacks| callbacks.push((*hook, Rc::new(callback))));
    Ok(WindowWatcher { hooks: vec![hook] })
}

impl Drop for WindowWatcher {
    fn drop(&mut self) {
        CALLBACKS.with_borrow_mut(|callbacks| {
            callbacks.retain(|(hook, _)| self.hooks.iter().all(|own| **own != *hook));
        });
    }
}

/// `thread` limits the events to one thread; zero means all of them.
fn install(first: u32, last: u32, thread: u32) -> Result<Owned<HWINEVENTHOOK>> {
    // SAFETY: `on_event` has the required signature and is never unloaded.
    let hook = unsafe {
        SetWinEventHook(
            first,
            last,
            None,
            Some(on_event),
            0,
            thread,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_invalid() {
        return Err(last_error());
    }
    // SAFETY: the hook was just installed and nothing else owns it.
    Ok(unsafe { Owned::new(hook) })
}

extern "system" fn on_event(
    hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF.cast_signed() {
        return;
    }
    let Some(change) = change_for(event, WindowId::from_handle(window)) else {
        return;
    };
    // The parent of a closed window is unknown, so `Vanished` is always reported.
    if !matches!(change, WindowChange::Vanished(_)) && !is_top_level(window) {
        return;
    }
    if let Some(callback) = callback_of(hook) {
        callback(change);
    }
}

/// Returns a clone, so that the callback itself may start or stop a watcher.
fn callback_of(hook: HWINEVENTHOOK) -> Option<Callback> {
    CALLBACKS.with_borrow(|callbacks| {
        callbacks
            .iter()
            .find(|(candidate, _)| *candidate == hook)
            .map(|(_, callback)| Rc::clone(callback))
    })
}

fn change_for(event: u32, window: WindowId) -> Option<WindowChange> {
    Some(match event {
        EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED => WindowChange::Appeared(window),
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED => {
            WindowChange::Vanished(window)
        }
        EVENT_SYSTEM_FOREGROUND => WindowChange::Focused(window),
        EVENT_OBJECT_NAMECHANGE => WindowChange::Renamed(window),
        EVENT_SYSTEM_MINIMIZESTART => WindowChange::Minimised(window),
        EVENT_SYSTEM_MINIMIZEEND => WindowChange::Restored(window),
        EVENT_SYSTEM_MOVESIZESTART => WindowChange::MoveStarted(window),
        EVENT_SYSTEM_MOVESIZEEND => WindowChange::Moved(window),
        EVENT_OBJECT_LOCATIONCHANGE => WindowChange::Displaced(window),
        _ => return None,
    })
}

fn is_top_level(window: HWND) -> bool {
    // SAFETY: accepts any handle and only reads.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    root == window
}

#[cfg(test)]
mod tests {
    use windows::core::w;

    use super::{
        super::{
            minimise,
            test_window::{TestWindow, pump_until},
        },
        *,
    };

    #[test]
    fn own_window_is_reported_until_the_watcher_is_dropped() -> Result<()> {
        let changes: Rc<RefCell<Vec<WindowChange>>> = Rc::default();
        let recorder = Rc::clone(&changes);
        let watcher = watch(move |change| recorder.borrow_mut().push(change))?;
        let reported = |change| pump_until(|| changes.borrow().contains(&change));

        let window = TestWindow::create(w!("Ledge watch test"))?;
        let id = window.id();
        assert!(reported(WindowChange::Appeared(id)));
        minimise(id)?;
        assert!(reported(WindowChange::Minimised(id)));
        drop(window);
        assert!(reported(WindowChange::Vanished(id)));

        drop(watcher);
        assert_eq!(Rc::strong_count(&changes), 1);
        Ok(())
    }
}
