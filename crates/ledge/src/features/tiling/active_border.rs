//! The border of the active window takes the accent colour.

use std::cell::{Cell, RefCell};

use ledge_core::{accent::Accent, color::Rgba, style::Scheme, switch::Switch};
use ledge_win::{
    Result,
    shell::Waker,
    window_border::ColoredBorder,
    windows_list::{self, WindowChange, WindowId, WindowWatcher},
};

use crate::features::listening::Listening;

pub struct ActiveBorder {
    waker: Waker,
    listening: RefCell<Listening<WindowWatcher>>,
    accent: Cell<Accent>,
    /// The last window looked at, even one that has no border to colour.
    judged: Cell<Option<WindowId>>,
    colored: RefCell<Option<ColoredBorder>>,
}

impl ActiveBorder {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            listening: RefCell::default(),
            accent: Cell::default(),
            judged: Cell::default(),
            colored: RefCell::default(),
        }
    }

    /// Applies the settings.
    pub fn follow(&self, switch: Switch, accent: Accent) {
        let waker = self.waker;
        self.listening
            .borrow_mut()
            .follow(switch, || watch_focus(waker));
        if self.accent.replace(accent) != accent {
            self.colored.take();
            self.judged.take();
        }
        self.poll();
    }

    /// Follows the active window.
    pub fn poll(&self) {
        let active = match self.listening.borrow().connected() {
            Some(_) => windows_list::foreground(),
            None => None,
        };
        if self.judged.replace(active) == active {
            return;
        }
        // The former window gets its colour back first.
        let mut colored = self.colored.borrow_mut();
        *colored = None;
        // A window that refuses, such as one of an administrator, keeps its own border.
        *colored = active
            .filter(|window| is_app(*window))
            .and_then(|window| ColoredBorder::new(window, bytes(self.accent.get())).ok());
    }
}

fn watch_focus(waker: Waker) -> Result<WindowWatcher> {
    windows_list::watch(move |change| {
        if matches!(change, WindowChange::Focused(_)) {
            waker.wake();
        }
    })
}

/// The desktop, the menus and the panels of Ledge have no border to colour.
fn is_app(window: WindowId) -> bool {
    windows_list::list().is_ok_and(|windows| windows.iter().any(|other| other.id == window))
}

/// The bright version of the accent, which shows on any wallpaper.
fn bytes(accent: Accent) -> (u8, u8, u8) {
    let Rgba { r, g, b, .. } = accent.color(Scheme::Dark);
    (r, g, b)
}
