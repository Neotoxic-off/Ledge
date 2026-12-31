//! How the windows turn when the selection changes.

use std::time::Instant;

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};

use crate::panel::to_single;

/// What one step of the wheel, and its arrival, move on the screen.
const STEP: Dip = Dip(600.0);
const ARRIVAL: Dip = Dip(100.0);

pub struct Wheel {
    count: usize,
    selected: usize,
    /// Counted in windows, without ever going back to zero.
    position: Spring,
    arrival: Spring,
    was_moving: bool,
}

impl Wheel {
    pub fn new(count: usize, selected: usize, (motion, now): (Motion, Instant)) -> Self {
        let mut arrival = Spring::new(0.0, motion, now).with_travel(ARRIVAL);
        arrival.retarget_for(Purpose::Quick, 1.0, now);
        Self {
            count,
            selected,
            position: Spring::new(0.0, motion, now).with_travel(STEP),
            arrival,
            was_moving: true,
        }
    }

    /// Turns to a window by the shortest way, from wherever the wheel is and at its speed.
    pub fn follow(&mut self, selected: usize, now: Instant) {
        if selected == self.selected {
            return;
        }
        let steps = shortest(self.selected, selected, self.count);
        self.selected = selected;
        let target = self.position.target() + f64::from(steps);
        self.position.retarget_for(Purpose::Quick, target, now);
        self.was_moving = true;
    }

    /// How far the wheel is past the selected window, in windows.
    pub fn turn(&self, now: Instant) -> f32 {
        to_single(self.position.sample(now).position - self.position.target())
    }

    /// From 0 when the switcher opens to 1.
    pub fn arrival(&self, now: Instant) -> f32 {
        to_single(self.arrival.sample(now).position).clamp(0.0, 1.0)
    }

    /// Whether a frame is due: during a movement, and once more at its end.
    pub fn has_moved(&mut self, now: Instant) -> bool {
        let was_moving = self.was_moving;
        self.was_moving = !(self.position.is_settled(now) && self.arrival.is_settled(now));
        was_moving
    }
}

/// The steps from one window to another, to the right when positive.
fn shortest(from: usize, to: usize, count: usize) -> i32 {
    let signed = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
    let (straight, count) = (signed(to) - signed(from), signed(count));
    if count <= 2 {
        return straight;
    }
    let forward = straight.rem_euclid(count);
    if forward > count / 2 {
        forward - count
    } else {
        forward
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_wheel_takes_the_shortest_way() {
        assert_eq!(shortest(0, 1, 5), 1);
        assert_eq!(shortest(4, 0, 5), 1);
        assert_eq!(shortest(0, 4, 5), -1);
        assert_eq!(shortest(38, 1, 40), 3);
        assert_eq!(shortest(1, 0, 2), -1);
        assert_eq!(shortest(0, 0, 1), 0);
    }

    #[test]
    fn the_wheel_stops_on_the_window_and_asks_for_a_last_frame() {
        let now = Instant::now();
        let mut wheel = Wheel::new(5, 4, (Motion::Bouncy, now));
        wheel.follow(0, now);
        assert!((wheel.turn(now) + 1.0).abs() < 0.001);
        assert!(wheel.has_moved(now));
        let later = now + Duration::from_secs(2);
        assert!(wheel.has_moved(later) && !wheel.has_moved(later));
        assert!(wheel.turn(later).abs() < 0.001 && wheel.arrival(later) >= 1.0);
    }

    #[test]
    fn a_wheel_without_motion_is_already_there() {
        let now = Instant::now();
        let mut wheel = Wheel::new(3, 0, (Motion::Off, now));
        wheel.follow(1, now);
        assert!(wheel.turn(now).abs() < 0.001 && wheel.arrival(now) >= 1.0);
    }
}
