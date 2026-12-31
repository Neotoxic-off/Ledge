//! The mark of the current desktop, which slides from dot to dot and stretches on its way.

use std::time::Instant;

use ledge_core::spring::{Motion, Purpose, Spring};

use super::CAPSULE;
use crate::panel::to_single;

/// How far ahead of the capsule its front reaches, in seconds of its speed. This is the period of the
/// spring for quick moves, so the front arrives first and never goes too far.
const REACH: f64 = 1.0 / 30.0;

/// The capsule at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub left: f32,
    pub width: f32,
}

#[derive(Default)]
pub struct Capsule {
    /// `None` while there is no current desktop to mark.
    left: Option<Spring>,
    /// It has moved since the last frame, which may be the final one.
    is_warm: bool,
}

impl Capsule {
    /// Goes to `target`, or starts there when it was not visible.
    pub fn follow(&mut self, target: Option<f32>, (motion, now): (Motion, Instant)) {
        let Some(place) = target.map(f64::from) else {
            self.left = None;
            return;
        };
        let left = self
            .left
            .get_or_insert_with(|| Spring::new(place, motion, now));
        if (left.target() - place).abs() > f64::EPSILON {
            left.retarget_for(Purpose::Quick, place, now);
            self.is_warm = true;
        }
    }

    pub fn set_motion(&mut self, motion: Motion, now: Instant) {
        if let Some(left) = &mut self.left {
            left.set_motion(motion, now);
        }
    }

    pub fn stretch(&self, now: Instant) -> Option<Stretch> {
        let moving = self.left.as_ref()?.sample(now);
        let reach = moving.velocity * REACH;
        // Progresses have few decimals and a small range; lengths are read in thousands of dip.
        let length = |value: f64| to_single(value / 1000.0) * 1000.0;
        Some(Stretch {
            left: length(moving.position + reach.min(0.0)),
            width: CAPSULE + length(reach.abs()),
        })
    }

    /// Whether a frame is due: during a movement, and once more at its end.
    pub fn has_moved(&mut self, now: Instant) -> bool {
        let was_warm = self.is_warm;
        self.is_warm = !self.is_settled(now);
        was_warm
    }

    pub fn is_settled(&self, now: Instant) -> bool {
        self.left.as_ref().is_none_or(|left| left.is_settled(now))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const RESTING: Stretch = Stretch {
        left: 6.0,
        width: CAPSULE,
    };

    fn at_first_dot(motion: Motion, now: Instant) -> Capsule {
        let mut capsule = Capsule::default();
        capsule.follow(Some(RESTING.left), (motion, now));
        capsule
    }

    #[test]
    fn it_starts_in_place_without_a_movement() {
        let now = Instant::now();
        let mut capsule = at_first_dot(Motion::Calm, now);
        assert_eq!(capsule.stretch(now), Some(RESTING));
        assert!(capsule.is_settled(now) && !capsule.has_moved(now));
        capsule.follow(None, (Motion::Calm, now));
        assert_eq!(capsule.stretch(now), None);
    }

    #[test]
    fn it_stretches_on_its_way_and_stays_between_the_two_dots() {
        let now = Instant::now();
        let mut capsule = at_first_dot(Motion::Calm, now);
        capsule.follow(Some(58.0), (Motion::Calm, now));
        let on_its_way: Vec<Stretch> = (0..400)
            .filter_map(|millis| capsule.stretch(now + Duration::from_millis(millis)))
            .collect();
        let widest = on_its_way.iter().map(|one| one.width).fold(0.0, f32::max);
        assert!(widest > CAPSULE + 10.0, "{widest}");
        for one in on_its_way {
            let right = one.left + one.width;
            assert!(one.left > 5.0 && right < 58.0 + CAPSULE + 1.0, "{one:?}");
        }
        let later = now + Duration::from_secs(2);
        assert!(capsule.has_moved(later) && !capsule.has_moved(later));
        let arrived = Stretch {
            left: 58.0,
            ..RESTING
        };
        assert_eq!(capsule.stretch(later), Some(arrived));
    }

    #[test]
    fn without_motion_it_is_there_at_once() {
        let now = Instant::now();
        let mut capsule = at_first_dot(Motion::Off, now);
        capsule.follow(Some(32.0), (Motion::Off, now));
        assert!(capsule.is_settled(now));
        assert_eq!(capsule.stretch(now).map(|one| one.width), Some(CAPSULE));
    }
}
