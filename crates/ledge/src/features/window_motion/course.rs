//! Which way a picture goes, and whether the real window is on the screen meanwhile.

use std::time::Instant;

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};

/// What is left of the travel when the picture gives way to the window.
const LANDING: f64 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Icon,
    Window,
}

impl End {
    const fn progress(self) -> f64 {
        match self {
            Self::Icon => 0.0,
            Self::Window => 1.0,
        }
    }

    const fn opposite(self) -> Self {
        match self {
            Self::Icon => Self::Window,
            Self::Window => Self::Icon,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealWindow {
    Minimised,
    /// Asked to come back at this moment, by Ledge or by anything else.
    Back(Instant),
}

pub struct Course {
    /// 0 at the icon, 1 at the window.
    progress: Spring,
    target: End,
    real: RealWindow,
}

impl Course {
    /// Leaves one end for the other. The real window is minimised.
    pub fn leave(start: End, (motion, travel): (Motion, Dip), now: Instant) -> Self {
        let mut course = Self {
            progress: Spring::new(start.progress(), motion, now).with_travel(travel),
            target: start,
            real: RealWindow::Minimised,
        };
        course.turn_back(now);
        course
    }

    pub const fn target(&self) -> End {
        self.target
    }

    pub const fn real(&self) -> RealWindow {
        self.real
    }

    pub fn turn_back(&mut self, now: Instant) {
        self.head_for(self.target.opposite(), now);
    }

    /// The real window was minimised. Not news while Ledge itself keeps it minimised.
    pub fn window_left(&mut self, now: Instant) {
        if self.real != RealWindow::Minimised {
            self.real = RealWindow::Minimised;
            self.head_for(End::Icon, now);
        }
    }

    /// The real window is on the screen again: the picture can only join it.
    pub fn window_came_back(&mut self, now: Instant) {
        if self.real == RealWindow::Minimised {
            self.real = RealWindow::Back(now);
            self.head_for(End::Window, now);
        }
    }

    pub fn position(&self, now: Instant) -> f64 {
        self.progress.sample(now).position
    }

    pub fn has_arrived(&self, now: Instant) -> bool {
        (self.position(now) - self.target.progress()).abs() < LANDING
    }

    fn head_for(&mut self, target: End, now: Instant) {
        if target != self.target {
            self.target = target;
            self.progress
                .retarget_for(Purpose::Close, target.progress(), now);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const HALFWAY: Duration = Duration::from_millis(60);
    const LONG_AFTER: Duration = Duration::from_secs(3);

    fn leave(start: End, now: Instant) -> Course {
        Course::leave(start, (Motion::Calm, Dip(800.0)), now)
    }

    #[test]
    fn a_window_that_comes_back_turns_the_picture_where_it_is() {
        let start = Instant::now();
        let turn = start + HALFWAY;
        let mut course = leave(End::Window, start);
        let before = course.position(turn);
        assert!(before > 0.0 && before < 1.0);
        course.window_came_back(turn);
        assert!((course.position(turn) - before).abs() < 1e-9);
        assert_eq!(course.target(), End::Window);
        assert!(course.has_arrived(turn + LONG_AFTER));
        assert_eq!(course.real(), RealWindow::Back(turn));
    }

    #[test]
    fn a_window_minimised_again_turns_the_picture_where_it_is() {
        let start = Instant::now();
        let (back, left) = (start + HALFWAY, start + 2 * HALFWAY);
        let mut course = leave(End::Window, start);
        course.window_came_back(back);
        let before = course.position(left);
        course.window_left(left);
        assert!((course.position(left) - before).abs() < 1e-9);
        assert_eq!(course.target(), End::Icon);
        assert_eq!(course.real(), RealWindow::Minimised);
    }

    #[test]
    fn late_news_of_what_ledge_did_changes_nothing() {
        let start = Instant::now();
        let mut course = leave(End::Window, start);
        course.turn_back(start + HALFWAY);
        course.window_left(start + HALFWAY);
        assert_eq!(course.target(), End::Window);
        assert_eq!(course.real(), RealWindow::Minimised);
    }
}
