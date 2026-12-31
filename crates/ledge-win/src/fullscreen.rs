//! Tells when Ledge has to step aside for a full-screen app.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GWL_STYLE, GetClassNameW, GetWindowLongPtrW, IsWindowVisible, WS_CAPTION,
    },
};

use crate::{
    Result,
    interop::text_until_zero,
    monitors::Monitor,
    process::ProcessId,
    surface::Bounds,
    windows_list::{self, WindowChange, WindowId, WindowState, WindowWatcher},
};

const CLASS_NAME_CAPACITY: usize = 256;
/// The desktop, Task View and the Start menu cover the screen without being full-screen apps.
const SHELL_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "Windows.UI.Core.CoreWindow",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caption {
    Present,
    Absent,
}

/// Reports until it is dropped.
#[must_use = "full screen is no longer reported once this is dropped"]
pub struct FullScreenWatcher {
    follower: Rc<Follower>,
    _changes: WindowWatcher,
}

struct Follower {
    monitor: Monitor,
    /// The app that has the screen.
    full: Cell<Option<WindowId>>,
    /// Follows the window in use: a browser enters full screen without losing the focus.
    moves: RefCell<Option<WindowWatcher>>,
    callback: Box<dyn Fn()>,
}

/// Calls `callback` on this thread, from its message loop, each time an app covers `monitor` or
/// uncovers it.
///
/// # Errors
/// Fails when Windows refuses the hooks.
pub fn watch(monitor: Monitor, callback: impl Fn() + 'static) -> Result<FullScreenWatcher> {
    let follower = Rc::new(Follower {
        monitor,
        full: Cell::new(None),
        moves: RefCell::new(None),
        callback: Box::new(callback),
    });
    // The hooks only borrow the follower, which owns one of them.
    let weak = Rc::downgrade(&follower);
    let changes = windows_list::watch(move |change| match (weak.upgrade(), change) {
        (Some(live), WindowChange::Focused(window)) => follow(&live, window),
        // The app can close or shrink while the user works on another screen.
        (Some(live), _) if live.full.get().is_some() => live.check(),
        _ => {}
    })?;
    if let Some(window) = windows_list::foreground() {
        follow(&follower, window);
    }
    Ok(FullScreenWatcher {
        follower,
        _changes: changes,
    })
}

impl FullScreenWatcher {
    /// True while an app covers the whole screen. It stays true when the user goes to another screen
    /// and leaves the app there.
    #[must_use]
    pub fn is_covered(&self) -> bool {
        self.follower.find().is_some()
    }
}

fn follow(follower: &Rc<Follower>, window: WindowId) {
    let weak = Rc::downgrade(follower);
    let moves = windows_list::watch_moves(window, move |_| {
        if let Some(live) = weak.upgrade() {
            live.check();
        }
    });
    // Without it, only a change of window is noticed.
    follower.moves.replace(moves.ok());
    follower.check();
}

impl Follower {
    fn check(&self) {
        let was_covered = self.full.get().is_some();
        if self.find().is_some() != was_covered {
            (self.callback)();
        }
    }

    fn find(&self) -> Option<WindowId> {
        let used = windows_list::foreground();
        let found = used
            .filter(|&window| has_whole_screen(window, &self.monitor))
            .or_else(|| {
                let is_elsewhere = used.is_none_or(|window| !is_on(window, &self.monitor));
                self.full
                    .get()
                    .filter(|&kept| is_elsewhere && has_whole_screen(kept, &self.monitor))
            });
        self.full.set(found);
        found
    }
}

/// True when the middle of the window is on the screen.
fn is_on(window: WindowId, monitor: &Monitor) -> bool {
    windows_list::outer_bounds(window).is_ok_and(|bounds| {
        let x = bounds.x.saturating_add_unsigned(bounds.width / 2);
        let y = bounds.y.saturating_add_unsigned(bounds.height / 2);
        covers(
            monitor.bounds,
            Bounds {
                x,
                y,
                width: 1,
                height: 1,
            },
        )
    })
}

/// True for an app that covers the whole of `monitor`.
fn has_whole_screen(window: WindowId, monitor: &Monitor) -> bool {
    let handle = window.handle();
    // SAFETY: accepts any handle and only reads.
    let is_visible = unsafe { IsWindowVisible(handle) }.as_bool();
    if !is_visible || is_own(handle) || is_shell(handle) {
        return false;
    }
    windows_list::outer_bounds(window).is_ok_and(|bounds| {
        covers(bounds, monitor.bounds)
            && !is_plain_maximised(windows_list::state(window), caption_of(handle))
    })
}

fn covers(window: Bounds, monitor: Bounds) -> bool {
    window.x <= monitor.x
        && window.y <= monitor.y
        && window.x.saturating_add_unsigned(window.width)
            >= monitor.x.saturating_add_unsigned(monitor.width)
        && window.y.saturating_add_unsigned(window.height)
            >= monitor.y.saturating_add_unsigned(monitor.height)
}

/// Without a taskbar, a maximised window also covers the whole screen. It keeps its caption, which
/// full-screen apps remove.
fn is_plain_maximised(state: WindowState, caption: Caption) -> bool {
    state == WindowState::Maximised && caption == Caption::Present
}

fn caption_of(window: HWND) -> Caption {
    // SAFETY: accepts any handle and only reads.
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) }.cast_unsigned();
    let caption = usize::try_from(WS_CAPTION.0).unwrap_or(0);
    if style & caption == caption {
        Caption::Present
    } else {
        Caption::Absent
    }
}

fn is_own(window: HWND) -> bool {
    windows_list::process_of(window) == ProcessId(std::process::id())
}

fn is_shell(window: HWND) -> bool {
    let mut buffer = [0_u16; CLASS_NAME_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    unsafe { GetClassNameW(window, &mut buffer) };
    SHELL_CLASSES.contains(&text_until_zero(&buffer).as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Result, monitors};

    const SCREEN: Bounds = Bounds {
        x: -1080,
        y: -418,
        width: 1080,
        height: 1920,
    };

    #[test]
    fn a_window_covers_the_screen_only_when_it_reaches_every_edge() {
        let short = Bounds {
            height: SCREEN.height - 1,
            ..SCREEN
        };
        let shifted = Bounds {
            x: SCREEN.x + 1,
            ..SCREEN
        };
        assert!(covers(SCREEN, SCREEN));
        assert!(!covers(short, SCREEN));
        assert!(!covers(shifted, SCREEN));
    }

    #[test]
    fn only_a_maximised_window_with_a_caption_is_plain() {
        assert!(is_plain_maximised(WindowState::Maximised, Caption::Present));
        assert!(!is_plain_maximised(WindowState::Maximised, Caption::Absent));
        assert!(!is_plain_maximised(WindowState::Normal, Caption::Present));
    }

    #[test]
    fn at_most_one_screen_has_a_full_screen_app() -> Result<()> {
        let monitors = monitors::list()?;
        let covered = monitors.iter().filter(|monitor| {
            windows_list::foreground().is_some_and(|window| has_whole_screen(window, monitor))
        });
        assert!(covered.count() <= 1);
        Ok(())
    }
}
