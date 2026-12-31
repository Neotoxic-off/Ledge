//! What the user does with one window: put it away, keep it in front, enlarge it, move it.

mod dims;
mod drag;
mod fading;
mod filling;
mod pointer;
mod rules;
mod scratchpad;

use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

use anyhow::Context;
use ledge_core::{
    geometry::Rect,
    settings::{Feature, Settings},
    switch::Switch,
    tiling::{Direction, centred},
    window_rules::{DesktopNumber, Dimming, Step, WindowOpacity, stepped},
};
use ledge_win::{
    shell::Waker,
    shell_desktops,
    surface::Compositor,
    virtual_desktops::{self, DesktopId},
    windows_list::{
        self, LoanKind, Loans, WindowChange, WindowId, WindowInfo, WindowState, WindowWatcher,
    },
};

use super::{
    listening::Listening,
    placement::{Display, displays, to_rect},
    tiling::{Tiling, pixels},
};
use crate::preferences::Preferences;
use dims::Dims;
use drag::Drags;
use fading::Fading;
use filling::Filled;
pub use filling::Filling;
use pointer::PointerFocus;
use rules::Arrivals;

/// How far a key moves a window.
const STEP: i32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCommand {
    /// Shows the scratchpad, or hides it.
    Scratchpad,
    Active(ActiveCommand),
}

/// What the keyboard asks for the active window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveCommand {
    /// To a desktop, without going there.
    Send(DesktopNumber),
    /// To a desktop, with the user.
    Take(DesktopNumber),
    /// Into the scratchpad, or out of it.
    PutAway,
    Pin,
    Fill(Filling),
    Centre,
    Move(Direction),
}

pub struct Windows {
    waker: Waker,
    preferences: Rc<Preferences>,
    pub tiling: Rc<Tiling>,
    put_away: RefCell<Loans>,
    pinned: RefCell<Loans>,
    /// The pinned windows that shared the screen before.
    left_tiles: RefCell<Vec<WindowId>>,
    filled: RefCell<Vec<Filled>>,
    drags: RefCell<Listening<Drags>>,
    pointer: PointerFocus,
    fading: Fading,
    dims: RefCell<Dims>,
    arrivals: RefCell<Arrivals>,
    /// The last window in use that is an app: a menu or a panel does not count.
    active: Cell<Option<WindowId>>,
    watcher: RefCell<Listening<WindowWatcher>>,
    changes: Rc<Cell<Changes>>,
    /// The settings as they were last applied.
    followed: RefCell<Option<Rc<Settings>>>,
}

/// What the windows did since they were last looked at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Changes {
    /// One appeared or took the keyboard.
    has_moved_on: bool,
    /// One has another title, which counts only for a window that has just opened.
    has_new_title: bool,
}

impl Windows {
    pub fn start(
        folder: &Path,
        waker: Waker,
        preferences: &Rc<Preferences>,
    ) -> ledge_win::Result<Self> {
        Ok(Self {
            waker,
            preferences: Rc::clone(preferences),
            tiling: Rc::new(Tiling::start(waker, Rc::clone(preferences))?),
            put_away: RefCell::new(Loans::open(folder, LoanKind::Hidden)),
            pinned: RefCell::new(Loans::open(folder, LoanKind::Front)),
            left_tiles: RefCell::default(),
            filled: RefCell::default(),
            drags: RefCell::default(),
            pointer: PointerFocus::new(folder),
            fading: Fading::start(folder, waker),
            dims: RefCell::default(),
            arrivals: RefCell::default(),
            active: Cell::default(),
            watcher: RefCell::default(),
            changes: Rc::default(),
            followed: RefCell::default(),
        })
    }

    /// Applies the settings.
    pub fn follow(&self, settings: &Rc<Settings>) {
        let former = self.followed.replace(Some(Rc::clone(settings)));
        if former.is_some_and(|former| Rc::ptr_eq(&former, settings)) {
            return;
        }
        let waker = self.waker;
        self.drags
            .borrow_mut()
            .follow(settings.feature(Feature::WindowDrag), || {
                Drags::start(waker)
            });
        self.pointer.follow(settings.feature(Feature::PointerFocus));
        let needs_windows = !settings.window_rules.is_empty() || has_effects(settings);
        self.watcher
            .borrow_mut()
            .follow(Switch::from(needs_windows), || self.watch());
        if !needs_windows {
            self.arrivals.take();
        }
        self.look_at_windows();
    }

    fn watch(&self) -> ledge_win::Result<WindowWatcher> {
        // Those that are already open keep their place.
        self.arrivals
            .replace(Arrivals::after(windows_list::every()?));
        let (changes, waker) = (Rc::clone(&self.changes), self.waker);
        windows_list::watch(move |change| {
            let mut seen = changes.get();
            match change {
                WindowChange::Appeared(_)
                | WindowChange::Focused(_)
                | WindowChange::Restored(_) => seen.has_moved_on = true,
                WindowChange::Renamed(_) => seen.has_new_title = true,
                _ => return,
            }
            if changes.replace(seen) != seen {
                waker.wake();
            }
        })
    }

    /// Takes what the hooks reported.
    pub fn poll(&self) {
        if let Some(drags) = self.drags.borrow().connected() {
            for change in drags.changes() {
                self.tiling.tell(change);
            }
        }
        let changes = self.changes.take();
        let is_waited_for = changes.has_new_title && self.arrivals.borrow().has_new();
        if changes.has_moved_on || is_waited_for {
            self.look_at_windows();
        }
    }

    /// Called every few seconds.
    pub fn tidy(&self) {
        self.put_away.borrow_mut().forget_closed();
        self.pinned.borrow_mut().forget_closed();
        let is_open = |window: &WindowId| windows_list::visible_bounds(*window).is_ok();
        self.left_tiles.borrow_mut().retain(is_open);
        self.forget_moved();
        self.arrivals.borrow_mut().retain(is_open);
        if let Some(drags) = self.drags.borrow().connected() {
            drags.keep_alive();
        }
        self.look_at_windows();
    }

    /// Applies the rules, and the effects that depend on the active window.
    fn look_at_windows(&self) {
        let settings = self.preferences.get();
        if self.watcher.borrow().connected().is_none() {
            self.active.set(None);
            self.fading.clear();
            self.dims.borrow_mut().follow(Dimming::MIN, None);
            return;
        }
        let windows = open_windows();
        let foreground = windows_list::foreground();
        if let Some(active) = windows.iter().find(|one| Some(one.id) == foreground) {
            self.active.set(Some(active.id));
        }
        self.receive(&windows, &settings);
        let active = self.active.get();
        self.fading.follow(&windows, active, &settings);
        let is_seen =
            |one: &&WindowInfo| Some(one.id) == active && one.state != WindowState::Minimised;
        let front = windows.iter().find(is_seen).map(|one| one.id);
        self.dims.borrow_mut().follow(settings.dimming, front);
    }

    /// Shows what follows the windows on the screen.
    pub fn animate(&self, compositor: &Compositor) {
        if let Err(error) = self.dims.borrow_mut().show(compositor) {
            eprintln!("ledge: cannot dim the screen: {error}");
        }
    }

    /// Leaves the keyboard where it is while a panel or a menu of Ledge is open.
    pub fn hold_focus(&self, is_held: bool) {
        self.pointer.hold(is_held);
    }

    pub fn run(&self, command: WindowCommand) -> anyhow::Result<()> {
        match command {
            WindowCommand::Scratchpad => self.toggle_scratchpad(),
            WindowCommand::Active(asked) => {
                active_window().map_or(Ok(()), |window| self.change(&window, asked))
            }
        }
    }

    fn change(&self, window: &WindowInfo, command: ActiveCommand) -> anyhow::Result<()> {
        match command {
            ActiveCommand::Send(number) => self.send(window.id, number).map(drop),
            ActiveCommand::Take(number) => self.take(window.id, number),
            ActiveCommand::PutAway => self.put_away_or_back(window.id),
            ActiveCommand::Pin => self.toggle_pin(window.id),
            ActiveCommand::Fill(filling) => self.fill(window, filling),
            ActiveCommand::Centre => self.float_to(window, |place, display| {
                centred(display.screen.work_area, (place.width, place.height))
            }),
            ActiveCommand::Move(direction) => self.float_to(window, |place, display| {
                let length = pixels(STEP, display.scale);
                let step = Step { direction, length };
                stepped(place, step, display.screen.work_area)
            }),
        }
    }

    fn send(&self, window: WindowId, number: DesktopNumber) -> anyhow::Result<DesktopId> {
        let desktop = virtual_desktops::numbered(number.get())?
            .with_context(|| format!("there is no desktop {}", number.get()))?;
        shell_desktops::send(window, desktop).context("cannot send a window to another desktop")?;
        self.tiling.release(window);
        Ok(desktop)
    }

    /// Windows goes to the desktop of a window that gets the keyboard.
    fn take(&self, window: WindowId, number: DesktopNumber) -> anyhow::Result<()> {
        let desktop = self.send(window, number)?;
        if windows_list::focus(window).is_err() {
            virtual_desktops::go_to(desktop)?;
        }
        Ok(())
    }

    fn toggle_pin(&self, window: WindowId) -> anyhow::Result<()> {
        if self.pinned.borrow().has(window) {
            self.pinned
                .borrow_mut()
                .end(window)
                .context("cannot unpin a window")?;
            self.join_tiles_again(window);
            return Ok(());
        }
        self.pin(window)
    }

    fn pin(&self, window: WindowId) -> anyhow::Result<()> {
        let taken = self.pinned.borrow_mut().take(window);
        taken.context("cannot pin a window")?;
        self.leave_tiles(window);
        Ok(())
    }

    fn leave_tiles(&self, window: WindowId) {
        if self.tiling.let_float(window) {
            self.left_tiles.borrow_mut().push(window);
        }
    }

    /// Only for a window that Ledge took out of the tiles.
    fn join_tiles_again(&self, window: WindowId) {
        let mut left = self.left_tiles.borrow_mut();
        let count = left.len();
        left.retain(|other| *other != window);
        if left.len() != count {
            self.tiling.take_back(window);
        }
    }

    /// Moves a window that floats. One that shares the screen has its place already.
    fn float_to(
        &self,
        window: &WindowInfo,
        place: impl FnOnce(Rect, &Display) -> Rect,
    ) -> anyhow::Result<()> {
        if window.state != WindowState::Normal || self.tiling.is_tiled(window.id) {
            return Ok(());
        }
        let current = to_rect(windows_list::visible_bounds(window.id)?);
        let Some(display) = display_under(window) else {
            return Ok(());
        };
        self.bring(window.id, place(current, &display), WindowState::Normal);
        Ok(())
    }
}

fn has_effects(settings: &Settings) -> bool {
    settings.inactive_opacity != WindowOpacity::MAX || settings.dimming != Dimming::MIN
}

fn open_windows() -> Vec<WindowInfo> {
    windows_list::list().unwrap_or_else(|error| {
        eprintln!("ledge: cannot list the open windows: {error}");
        Vec::new()
    })
}

/// The window that has the keyboard, when it is an app.
fn active_window() -> Option<WindowInfo> {
    let foreground = windows_list::foreground()?;
    open_windows().into_iter().find(|one| one.id == foreground)
}

fn display_under(window: &WindowInfo) -> Option<Display> {
    display_named(window.monitor.as_ref()?)
}

fn display_named(name: &str) -> Option<Display> {
    displays()
        .into_iter()
        .find(|display| display.screen.monitor.0 == name)
}
