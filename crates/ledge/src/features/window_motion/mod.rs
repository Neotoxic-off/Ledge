//! Windows that shrink into their icon in the bar and grow out of it.
//!
//! Nothing is loaded into other programs. When a window is minimised, by the bar or by anything
//! else, a live picture of it flies to its icon, and can turn back at any moment. For that, the
//! animation of Windows is off for the windows on the screen. It is given back to a window that
//! rests in the bar: Windows animates it when something else than the bar restores it, and Ledge
//! only tells where the icon is.

mod course;
mod flying;
mod path;
mod standing;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use ledge_core::{spring::Motion, switch::Switch};
use ledge_win::{
    Result,
    shell::Waker,
    surface::Bounds,
    window_flight::{IconPlaces, StillWindow, restored_bounds},
    windows_list::{self, WindowChange, WindowId, WindowState, WindowWatcher},
};

use super::listening::Listening;
use crate::desktop::Step;
use course::End;
use flying::{FlyingWindow, Progress};
use path::FlightPath;
use standing::Standing;

type Icons = Rc<RefCell<HashMap<WindowId, Bounds>>>;
type Changes = Rc<RefCell<Vec<WindowChange>>>;

/// What Windows asks and tells while the feature is on.
struct Links {
    _icons: IconPlaces,
    _watcher: WindowWatcher,
}

pub struct WindowMotion {
    waker: Waker,
    listening: RefCell<Listening<Links>>,
    motion: Cell<Motion>,
    icons: Icons,
    /// The windows minimised and restored since the last look, in order.
    changes: Changes,
    standing: RefCell<HashMap<WindowId, Standing>>,
    flying: RefCell<HashMap<WindowId, FlyingWindow>>,
}

impl WindowMotion {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            listening: RefCell::default(),
            motion: Cell::default(),
            icons: Icons::default(),
            changes: Changes::default(),
            standing: RefCell::default(),
            flying: RefCell::default(),
        }
    }

    pub fn follow(&self, switch: Switch, motion: Motion) {
        self.motion.set(motion);
        self.listening
            .borrow_mut()
            .follow(switch, || self.connect());
        if !self.can_fly() {
            // Windows animates every window again.
            self.standing.borrow_mut().clear();
        }
    }

    /// `icons` is only called while the feature is on.
    pub fn set_icons(&self, icons: impl FnOnce() -> HashMap<WindowId, Bounds>) {
        if !self.is_on() {
            return;
        }
        // First: a window that has just left must not be taken for one that rests.
        self.take_changes();
        self.icons.replace(icons());
        if self.can_fly() {
            self.follow_standing();
        }
    }

    /// Returns false when the step must be done without a flight.
    pub fn begin(&self, step: Step) -> bool {
        self.take_changes();
        let (Step::Minimise(window) | Step::Show(window)) = step;
        if let Some(flying) = self.flying.borrow_mut().get_mut(&window) {
            return flying.follow_click(step);
        }
        if !self.can_fly() {
            return false;
        }
        // Windows may have no picture of the window, or protect it: its own animation remains.
        let Ok(Some(flying)) = self.take_off(step) else {
            return false;
        };
        self.flying.borrow_mut().insert(window, flying);
        true
    }

    /// Returns true while another frame is needed.
    pub fn animate(&self) -> bool {
        self.take_changes();
        let mut flying = self.flying.borrow_mut();
        flying.retain(|_, window| match window.advance() {
            Ok(progress) => progress == Progress::Flying,
            Err(error) => {
                eprintln!("ledge: a window stopped on its way: {error}");
                window.finish();
                false
            }
        });
        !flying.is_empty()
    }

    fn connect(&self) -> Result<Links> {
        let (icons, changes, waker) =
            (Rc::clone(&self.icons), Rc::clone(&self.changes), self.waker);
        Ok(Links {
            _icons: IconPlaces::publish(move |window| icons.borrow().get(&window).copied())?,
            _watcher: windows_list::watch(move |change| {
                if matches!(
                    change,
                    WindowChange::Minimised(_) | WindowChange::Restored(_)
                ) {
                    changes.borrow_mut().push(change);
                    waker.wake();
                }
            })?,
        })
    }

    fn is_on(&self) -> bool {
        self.listening.borrow().connected().is_some()
    }

    fn can_fly(&self) -> bool {
        self.is_on() && self.motion.get() != Motion::Off
    }

    fn follow_standing(&self) {
        let (icons, flying) = (self.icons.borrow(), self.flying.borrow());
        let mut standing = self.standing.borrow_mut();
        standing.retain(|window, _| icons.contains_key(window));
        for window in icons.keys().filter(|window| !flying.contains_key(window)) {
            standing.entry(*window).or_default().follow(*window);
        }
    }

    fn take_changes(&self) {
        for change in self.changes.take() {
            match change {
                WindowChange::Minimised(window) => self.follow_minimised(window),
                WindowChange::Restored(window) => {
                    if let Some(flying) = self.flying.borrow_mut().get_mut(&window) {
                        flying.window_came_back();
                    }
                }
                _ => {}
            }
        }
    }

    /// Something minimised a window: the bar, its own button, a shortcut of Windows or its program.
    fn follow_minimised(&self, window: WindowId) {
        let mut flying = self.flying.borrow_mut();
        if let Some(current) = flying.get_mut(&window) {
            current.window_left();
            return;
        }
        if !self.can_fly() {
            return;
        }
        let Some((still, place)) = self.leave(window) else {
            return;
        };
        // Without a picture the window is minimised all the same, at once.
        if let Ok(Some(started)) = self.prepare(still, place, End::Window) {
            flying.insert(window, started);
        }
    }

    /// `None` when Windows animates this window itself.
    fn leave(&self, window: WindowId) -> Option<(StillWindow, Bounds)> {
        let mut standing = self.standing.borrow_mut();
        let known = standing.get_mut(&window)?;
        let place = known.place()?;
        Some((known.leave()?, place))
    }

    fn take_off(&self, step: Step) -> Result<Option<FlyingWindow>> {
        match step {
            Step::Minimise(window) => {
                let place = windows_list::visible_bounds(window)?;
                let still = match self.leave(window) {
                    Some((still, _)) => still,
                    None => StillWindow::hold(window)?,
                };
                let flying = self.prepare(still, place, End::Window)?;
                if flying.is_some() {
                    windows_list::minimise(window)?;
                }
                Ok(flying)
            }
            Step::Show(window) if windows_list::state(window) == WindowState::Minimised => {
                let known = self
                    .standing
                    .borrow()
                    .get(&window)
                    .and_then(Standing::place);
                let place = known.map_or_else(|| restored_bounds(window), Ok)?;
                self.prepare(StillWindow::hold(window)?, place, End::Icon)
            }
            Step::Show(_) => Ok(None),
        }
    }

    fn prepare(
        &self,
        still: StillWindow,
        place: Bounds,
        start: End,
    ) -> Result<Option<FlyingWindow>> {
        let Some(icon) = self.icons.borrow().get(&still.window()).copied() else {
            return Ok(None);
        };
        let path = FlightPath {
            icon,
            window: place,
        };
        FlyingWindow::prepare(still, path, (start, self.motion.get())).map(Some)
    }
}
