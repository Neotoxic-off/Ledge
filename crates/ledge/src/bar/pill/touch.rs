//! How a pill answers to the pointer: a light that glides between its controls, and a lens over its icons.

use std::{f32::consts::PI, time::Instant};

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};
use ledge_win::canvas::Rect;

use crate::{panel::to_single, ui::Point};

/// What the strengths stand for on the screen.
const TRAVEL: Dip = Dip(24.0);
/// How far the lens reaches on each side of the pointer.
const LENS_REACH: f32 = 96.0;
const LENS_GROWTH: f32 = 0.4;
const PRESSED_SCALE: f32 = 0.12;

/// The pill as the pointer leaves it at one instant.
#[derive(Debug, Clone, Copy, Default)]
pub struct Feel {
    /// Where the pointer is along the pill.
    x: f32,
    /// From 0, away, to 1, on the pill.
    presence: f32,
    /// From 0 to 1, while a button is held down.
    press: f32,
    /// The left side and the width of the light.
    light: (f32, f32),
}

impl Feel {
    /// How much larger something centred on `x` is drawn.
    pub fn scale_at(&self, x: f32) -> f32 {
        let distance = (x - self.x).abs() / LENS_REACH;
        if distance >= 1.0 {
            return 1.0;
        }
        let near = f32::midpoint((PI * distance).cos(), 1.0);
        1.0 + near * self.presence * PRESSED_SCALE.mul_add(-3.0 * self.press, LENS_GROWTH)
    }

    /// From 0, away, to 1, on a control of the pill.
    pub const fn presence(&self) -> f32 {
        self.presence.clamp(0.0, 1.0)
    }

    /// The light under the control that is pointed at, and its strength.
    pub fn light(&self, pill: Rect, inset: f32) -> (Rect, f32) {
        let sink = inset + 2.0 * self.press;
        let (left, width) = self.light;
        let area = Rect::new(
            left + sink - inset,
            pill.y + sink,
            (width - 2.0 * (sink - inset)).max(0.0),
            pill.height - 2.0 * sink,
        );
        (area, self.presence())
    }
}

pub struct Touch {
    x: Spring,
    left: Spring,
    width: Spring,
    presence: Spring,
    press: Spring,
    /// Something has moved since the last frame, which may be the final one.
    is_warm: bool,
}

impl Touch {
    pub fn new(now: Instant) -> Self {
        let still = Spring::new(0.0, Motion::Off, now);
        Self {
            x: still,
            left: still,
            width: still,
            presence: still.with_travel(TRAVEL),
            press: still.with_travel(TRAVEL),
            is_warm: false,
        }
    }

    pub fn set_motion(&mut self, motion: Motion, now: Instant) {
        for spring in [
            &mut self.x,
            &mut self.left,
            &mut self.width,
            &mut self.presence,
            &mut self.press,
        ] {
            spring.set_motion(motion, now);
        }
    }

    /// The pointer is at a point of the pill, over a control or between two.
    pub fn point(&mut self, pointer: Option<Point>, control: Option<Rect>, now: Instant) {
        self.is_warm = true;
        let was_away = self.presence.target() <= 0.0;
        if let Some(at) = pointer {
            follow(&mut self.x, at.x, (was_away, now));
        }
        if let Some(area) = control {
            follow(&mut self.left, area.x, (was_away, now));
            follow(&mut self.width, area.width, (was_away, now));
        }
        let presence = if control.is_some() { 1.0 } else { 0.0 };
        change(&mut self.presence, presence, now);
        if pointer.is_none() {
            self.press(false, now);
        }
    }

    pub fn press(&mut self, is_down: bool, now: Instant) {
        self.is_warm = true;
        change(&mut self.press, if is_down { 1.0 } else { 0.0 }, now);
    }

    pub fn feel(&self, now: Instant) -> Feel {
        let read = |spring: &Spring| to_single(spring.sample(now).position);
        // Progresses have few decimals and a small range; lengths are read in thousands of dip.
        let length = |spring: &Spring| to_single(spring.sample(now).position / 1000.0) * 1000.0;
        Feel {
            x: length(&self.x),
            presence: read(&self.presence),
            press: read(&self.press),
            light: (length(&self.left), length(&self.width)),
        }
    }

    /// Whether a frame is due: during a movement, and once more at its end.
    pub fn has_moved(&mut self, now: Instant) -> bool {
        let was_warm = self.is_warm;
        self.is_warm = !self.is_settled(now);
        was_warm
    }

    pub fn is_settled(&self, now: Instant) -> bool {
        [
            &self.x,
            &self.left,
            &self.width,
            &self.presence,
            &self.press,
        ]
        .into_iter()
        .all(|spring| spring.is_settled(now))
    }
}

/// Goes to `target`, or starts there when the pointer has just arrived.
fn follow(spring: &mut Spring, target: f32, (is_new, now): (bool, Instant)) {
    change(spring, f64::from(target), now);
    if is_new {
        spring.finish(now);
    }
}

fn change(spring: &mut Spring, target: f64, now: Instant) {
    if (spring.target() - target).abs() > f64::EPSILON {
        spring.retarget_for(Purpose::Quick, target, now);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const CONTROL: Rect = Rect::new(40.0, 0.0, 44.0, 48.0);

    #[test]
    fn the_icon_under_the_pointer_is_the_largest() {
        let now = Instant::now();
        let mut touch = Touch::new(now);
        touch.set_motion(Motion::Calm, now);
        touch.point(Some(Point { x: 62.0, y: 20.0 }), Some(CONTROL), now);
        let later = now + Duration::from_secs(2);
        assert!(!touch.is_settled(now) && touch.is_settled(later));
        let feel = touch.feel(later);
        let (under, beside) = (feel.scale_at(62.0), feel.scale_at(106.0));
        assert!((under - 1.4).abs() < 0.01, "{under}");
        assert!(beside > 1.0 && beside < under, "{beside}");
        assert_eq!(feel.scale_at(200.0), 1.0);
    }

    #[test]
    fn everything_comes_back_when_the_pointer_leaves() {
        let now = Instant::now();
        let mut touch = Touch::new(now);
        touch.point(Some(Point { x: 62.0, y: 20.0 }), Some(CONTROL), now);
        touch.point(None, None, now);
        assert_eq!(touch.feel(now).scale_at(62.0), 1.0);
        assert_eq!(touch.feel(now).light(CONTROL, 4.0).1, 0.0);
    }
}
