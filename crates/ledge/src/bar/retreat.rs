//! The bar slides out of the screen when nobody uses it, and comes back when the pointer touches the
//! edge.

use std::time::{Duration, Instant};

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    switch::Switch,
};

/// How long the bar stays after its last use.
const PAUSE: Duration = Duration::from_millis(2500);
const HERE: f64 = 0.0;
const AWAY: f64 = 1.0;

pub struct Retreat {
    /// Goes from [`HERE`] to [`AWAY`].
    course: Spring,
    motion: Motion,
    used_at: Instant,
    /// The last position still has to be shown.
    is_warm: bool,
}

impl Retreat {
    pub const fn new(now: Instant) -> Self {
        Self {
            course: Spring::new(HERE, Motion::Off, now),
            motion: Motion::Off,
            used_at: now,
            is_warm: false,
        }
    }

    /// The pointer touched the edge of the screen.
    pub fn call_back(&mut self, now: Instant) {
        self.used_at = now;
        self.go(HERE, now);
    }

    /// Decides whether the bar stays. Returns when to ask again, unless the bar leaves.
    pub fn update(
        &mut self,
        switch: Switch,
        is_used: bool,
        (motion, now): (Motion, Instant),
    ) -> Option<Instant> {
        if self.motion != motion {
            self.motion = motion;
            self.course.set_motion(motion, now);
        }
        if !switch.is_on() {
            self.call_back(now);
            return None;
        }
        if is_used {
            self.call_back(now);
        }
        let due = self.used_at + PAUSE;
        if now < due {
            return Some(due);
        }
        self.go(AWAY, now);
        None
    }

    fn go(&mut self, target: f64, now: Instant) {
        if self.course.target().total_cmp(&target).is_eq() {
            return;
        }
        let is_leaving = target > HERE;
        let purpose = if is_leaving {
            Purpose::Close
        } else {
            Purpose::Open
        };
        self.course.retarget_for(purpose, target, now);
        self.is_warm = true;
    }

    /// The bar leaves, or has left.
    pub fn is_leaving(&self) -> bool {
        self.course.target() > HERE
    }

    /// Nothing of the bar is on the screen.
    pub fn is_gone(&self, now: Instant) -> bool {
        self.is_leaving() && self.course.is_settled(now)
    }

    /// How far the bar is, from 0 to 1, when it moved since the last call.
    pub fn moved_to(&mut self, now: Instant) -> Option<f64> {
        let is_settled = self.course.is_settled(now);
        if is_settled && !self.is_warm {
            return None;
        }
        self.is_warm = !is_settled;
        Some(self.course.sample(now).position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING: Motion = Motion::Calm;

    #[test]
    fn it_leaves_after_a_pause_and_comes_back_when_called() {
        let start = Instant::now();
        let mut retreat = Retreat::new(start);
        let due = retreat.update(Switch::On, false, (TIMING, start));
        assert_eq!(due, Some(start + PAUSE));
        assert!(!retreat.is_leaving());

        let late = start + PAUSE;
        assert_eq!(retreat.update(Switch::On, false, (TIMING, late)), None);
        assert!(retreat.is_leaving() && !retreat.is_gone(late));
        let settled = late + Duration::from_secs(5);
        assert!(retreat.is_gone(settled));

        retreat.call_back(settled);
        assert!(!retreat.is_leaving());
        let next = retreat.update(Switch::On, false, (TIMING, settled));
        assert_eq!(next, Some(settled + PAUSE));
    }

    #[test]
    fn it_stays_while_it_is_used_or_switched_off() {
        for (switch, is_used) in [(Switch::On, true), (Switch::Off, false)] {
            let start = Instant::now();
            let mut retreat = Retreat::new(start);
            let late = start + 3 * PAUSE;
            retreat.update(switch, is_used, (TIMING, late));
            assert!(!retreat.is_leaving(), "{switch:?} {is_used}");
        }
    }

    #[test]
    fn the_last_position_is_given_once() {
        let start = Instant::now();
        let mut retreat = Retreat::new(start);
        assert_eq!(retreat.moved_to(start), None);
        let late = start + PAUSE;
        retreat.update(Switch::On, false, (TIMING, late));
        let settled = late + Duration::from_secs(5);
        assert_eq!(retreat.moved_to(settled), Some(AWAY));
        assert_eq!(retreat.moved_to(settled), None);
    }
}
