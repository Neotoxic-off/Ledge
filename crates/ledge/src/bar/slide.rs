//! A pill that slides along the bar to its new place.

use std::time::Instant;

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};
use ledge_win::canvas::whole_pixels;

use crate::{panel::to_single, ui::to_dip};

/// Progress is counted in whole parts of this.
const WHOLE: i32 = 10_000;

/// Positions are left sides, in real pixels.
pub struct Slide {
    from: i32,
    to: i32,
    progress: Spring,
}

impl Slide {
    // shortcut: a pill that changes its mind starts again from rest, keep its speed if it shows.
    pub fn new((from, to): (i32, i32), scale: f32, (motion, now): (Motion, Instant)) -> Self {
        let travel = Dip(to_dip(from.saturating_sub(to).saturating_abs(), scale));
        let mut progress = Spring::new(0.0, motion, now).with_travel(travel);
        progress.retarget_for(Purpose::Quick, 1.0, now);
        Self { from, to, progress }
    }

    pub const fn target(&self) -> i32 {
        self.to
    }

    /// The position at `now`, or `None` once it has arrived.
    pub fn position(&self, now: Instant) -> Option<i32> {
        if self.progress.is_settled(now) {
            return None;
        }
        let progress = to_single(self.progress.sample(now).position);
        let parts = whole_pixels(progress * 10_000.0).cast_signed();
        Some(self.from + (self.to - self.from) * parts / WHOLE)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_pill_goes_from_its_place_to_the_next_one() {
        let now = Instant::now();
        let slide = Slide::new((900, 700), 1.0, (Motion::Calm, now));
        assert_eq!(slide.position(now), Some(900));
        let later = slide.position(now + Duration::from_millis(50));
        assert!(later.is_some_and(|left| (700..900).contains(&left)));
        assert_eq!(slide.position(now + Duration::from_secs(5)), None);
    }

    #[test]
    fn without_motion_it_is_there_at_once() {
        let now = Instant::now();
        let slide = Slide::new((900, 700), 1.0, (Motion::Off, now));
        assert_eq!(slide.position(now), None);
    }
}
