//! One window on its way.

use std::time::{Duration, Instant};

use ledge_core::{spring::Motion, tokens::Dip};
use ledge_win::{
    Result,
    window_flight::{Flight, StillWindow},
    windows_list::{self, WindowId, WindowState},
};

use super::{
    course::{Course, End, RealWindow},
    path::FlightPath,
};
use crate::{desktop::Step, ui::to_dip};

/// How long the picture waits for a slow program to show its window.
const LONGEST_WAIT: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Flying,
    Done,
}

pub struct FlyingWindow {
    window: WindowId,
    path: FlightPath,
    flight: Flight,
    course: Course,
    _still: StillWindow,
}

impl FlyingWindow {
    /// Shows the picture at one end of the path, leaving for the other.
    pub fn prepare(
        still: StillWindow,
        path: FlightPath,
        (start, motion): (End, Motion),
    ) -> Result<Self> {
        let window = still.window();
        let flight = Flight::prepare(window, path.area())?;
        let now = Instant::now();
        let travel = Dip(to_dip(path.length(), 1.0));
        let course = Course::leave(start, (motion, travel), now);
        flight.show(path.pose(course.position(now)))?;
        Ok(Self {
            window,
            path,
            flight,
            course,
            _still: still,
        })
    }

    /// Does what the user asked in the bar. Returns false when the picture has no part in it.
    pub fn follow_click(&mut self, step: Step) -> bool {
        match (self.course.real(), step) {
            // The bar only sees a minimised window: any click turns the picture.
            (RealWindow::Minimised, _) => self.course.turn_back(Instant::now()),
            (RealWindow::Back(_), Step::Minimise(window)) => {
                if windows_list::minimise(window).is_err() {
                    return false;
                }
                self.course.window_left(Instant::now());
            }
            (RealWindow::Back(_), Step::Show(_)) => return false,
        }
        true
    }

    pub fn window_left(&mut self) {
        self.course.window_left(Instant::now());
    }

    pub fn window_came_back(&mut self) {
        // The news may be older than a new order to minimise.
        if windows_list::state(self.window) != WindowState::Minimised {
            self.course.window_came_back(Instant::now());
        }
    }

    pub fn advance(&mut self) -> Result<Progress> {
        let now = Instant::now();
        self.flight
            .show(self.path.pose(self.course.position(now)))?;
        if !self.course.has_arrived(now) {
            return Ok(Progress::Flying);
        }
        match (self.course.target(), self.course.real()) {
            (End::Icon, _) => Ok(Progress::Done),
            (End::Window, RealWindow::Minimised) => {
                windows_list::focus(self.window)?;
                self.course.window_came_back(now);
                Ok(Progress::Flying)
            }
            (End::Window, RealWindow::Back(since)) => {
                let is_back = windows_list::state(self.window) != WindowState::Minimised;
                Ok(if is_back || since.elapsed() > LONGEST_WAIT {
                    Progress::Done
                } else {
                    Progress::Flying
                })
            }
        }
    }

    /// Goes to the end at once, so that no failure keeps the window away.
    pub fn finish(&self) {
        if self.course.target() == End::Window
            && self.course.real() == RealWindow::Minimised
            && let Err(error) = windows_list::focus(self.window)
        {
            eprintln!("ledge: cannot show a window: {error}");
        }
    }
}
