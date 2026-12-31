//! Damped springs in closed form: the position at any instant does not depend on the frame rate.
//!
//! Positions are in dip and velocities in dip per second, because the limits of a movement are given in dip.

use std::f64::consts::PI;
use std::time::Instant;

use crate::tokens::Dip;

choices! {
    /// How the user wants the interface to move.
    #[derive(Default)]
    Motion {
        #[default]
        Bouncy => "Bouncy",
        Calm => "Calm",
        Off => "Off",
    }
}

/// What a movement is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Purpose {
    #[default]
    Open,
    Close,
    /// A press, a marker, a toggle, or a neighbour that makes room.
    Quick,
}

/// At rest, the error and the speed are both below these.
const REST_ERROR: f64 = 0.25;
const REST_SPEED: f64 = 1.0;

const BOUNCY_OPEN_STIFFNESS: f64 = 420.0;
const CALM_OPEN_STIFFNESS: f64 = 520.0;
const CLOSE_STIFFNESS: f64 = 700.0;
const QUICK_STIFFNESS: f64 = 900.0;
const QUICK_DAMPING: f64 = 54.0;
/// The most a bouncy movement passes its target, in dip and as a part of the travel.
const MAX_OVERSHOOT: f64 = 8.0;
const MAX_OVERSHOOT_RATIO: f64 = 0.08;

/// Where a spring is at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub position: f64,
    pub velocity: f64,
}

/// Behaviour of a spring that carries a mass of 1.
#[derive(Debug, Clone, Copy)]
struct Constants {
    /// Square root of the stiffness.
    frequency: f64,
    /// 1 is critical: the fastest movement without overshoot.
    damping_ratio: f64,
}

impl Constants {
    fn critical(stiffness: f64) -> Self {
        Self {
            frequency: stiffness.sqrt(),
            damping_ratio: 1.0,
        }
    }

    fn damped(stiffness: f64, damping: f64) -> Self {
        let frequency = stiffness.sqrt();
        Self {
            frequency,
            damping_ratio: damping / (2.0 * frequency),
        }
    }

    /// Damped just enough to respect the largest overshoot from the state `start`, relative to the target.
    ///
    /// `start` is in dip.
    fn bouncy(start: Sample) -> Self {
        let frequency = BOUNCY_OPEN_STIFFNESS.sqrt();
        // A mass thrown away from the target turns back before this distance.
        let travel = start.position.abs() + start.velocity.abs() / frequency;
        let overshoot = MAX_OVERSHOOT_RATIO.min(MAX_OVERSHOOT / travel);
        let decrement = -overshoot.ln();
        Self {
            frequency,
            damping_ratio: decrement / PI.hypot(decrement),
        }
    }

    /// The state after `time` seconds, relative to the target.
    fn advance(self, start: Sample, time: f64) -> Sample {
        if self.damping_ratio < 1.0 {
            self.advance_underdamped(start, time)
        } else {
            self.advance_critical(start, time)
        }
    }

    fn advance_underdamped(self, start: Sample, time: f64) -> Sample {
        let decay = self.damping_ratio * self.frequency;
        let ringing = self.frequency * (1.0 - self.damping_ratio * self.damping_ratio).sqrt();
        let envelope = (-decay * time).exp();
        let (sin, cos) = (ringing * time).sin_cos();
        let drift = start.velocity + decay * start.position;
        let pull = self.frequency * self.frequency * start.position + decay * start.velocity;
        Sample {
            position: envelope * (start.position * cos + drift / ringing * sin),
            velocity: envelope * (start.velocity * cos - pull / ringing * sin),
        }
    }

    fn advance_critical(self, start: Sample, time: f64) -> Sample {
        let envelope = (-self.frequency * time).exp();
        let drift = start.velocity + self.frequency * start.position;
        Sample {
            position: envelope * (start.position + drift * time),
            velocity: envelope * (start.velocity - self.frequency * drift * time),
        }
    }
}

/// A value moving towards a target.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    motion: Motion,
    purpose: Purpose,
    /// State at `started`, relative to the target.
    start: Sample,
    target: f64,
    started: Instant,
    /// 1 unless the value is a progress.
    dip_per_unit: f64,
}

impl Spring {
    /// A spring at rest on `value`, ready to open.
    #[must_use]
    pub const fn new(value: f64, motion: Motion, now: Instant) -> Self {
        Self {
            motion,
            purpose: Purpose::Open,
            start: Sample {
                position: 0.0,
                velocity: 0.0,
            },
            target: value,
            started: now,
            dip_per_unit: 1.0,
        }
    }

    /// For a value that is a progress from 0 to 1: the distance it stands for on the screen. Without it, the
    /// progress would be taken for a movement of 1 dip and would stop far too early.
    #[must_use]
    pub fn with_travel(self, travel: Dip) -> Self {
        Self {
            dip_per_unit: f64::from(travel.0),
            ..self
        }
    }

    #[must_use]
    pub const fn target(&self) -> f64 {
        self.target
    }

    /// Changes the destination for the same purpose, keeping the current position and velocity.
    pub fn retarget(&mut self, target: f64, now: Instant) {
        self.retarget_for(self.purpose, target, now);
    }

    /// Changes the destination and the purpose, keeping the current position and velocity.
    pub fn retarget_for(&mut self, purpose: Purpose, target: f64, now: Instant) {
        let current = self.sample(now);
        self.start = Sample {
            position: current.position - target,
            ..current
        };
        self.target = target;
        self.purpose = purpose;
        self.started = now;
    }

    /// Goes to the target at once.
    pub const fn finish(&mut self, now: Instant) {
        self.start = Sample {
            position: 0.0,
            velocity: 0.0,
        };
        self.started = now;
    }

    /// Follows a change of the user's choice, even in the middle of a movement.
    pub fn set_motion(&mut self, motion: Motion, now: Instant) {
        self.retarget(self.target, now);
        self.motion = motion;
    }

    /// The position and velocity to draw: exactly the target once at rest.
    #[must_use]
    pub fn sample(&self, now: Instant) -> Sample {
        let offset = self.offset(now);
        if self.is_at_rest(offset) {
            return Sample {
                position: self.target,
                velocity: 0.0,
            };
        }
        Sample {
            position: self.target + offset.position,
            ..offset
        }
    }

    /// True once the remaining movement is too small to see: the UI can stop drawing frames.
    #[must_use]
    pub fn is_settled(&self, now: Instant) -> bool {
        self.is_at_rest(self.offset(now))
    }

    /// The state at `now`, relative to the target.
    fn offset(&self, now: Instant) -> Sample {
        let time = now.saturating_duration_since(self.started).as_secs_f64();
        match self.constants() {
            Some(constants) => constants.advance(self.start, time),
            None => Sample {
                position: 0.0,
                velocity: 0.0,
            },
        }
    }

    fn in_dip(&self, state: Sample) -> Sample {
        Sample {
            position: state.position * self.dip_per_unit,
            velocity: state.velocity * self.dip_per_unit,
        }
    }

    fn is_at_rest(&self, offset: Sample) -> bool {
        let offset = self.in_dip(offset);
        offset.position.abs() < REST_ERROR && offset.velocity.abs() < REST_SPEED
    }

    /// `None` when nothing moves.
    fn constants(&self) -> Option<Constants> {
        match (self.motion, self.purpose) {
            (Motion::Off, _) => None,
            (Motion::Bouncy, Purpose::Open) => Some(Constants::bouncy(self.in_dip(self.start))),
            (Motion::Calm, Purpose::Open) => Some(Constants::critical(CALM_OPEN_STIFFNESS)),
            (_, Purpose::Close) => Some(Constants::critical(CLOSE_STIFFNESS)),
            (_, Purpose::Quick) => Some(Constants::damped(QUICK_STIFFNESS, QUICK_DAMPING)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::close;
    use std::time::Duration;

    const MOVES: [(Motion, Purpose); 4] = [
        (Motion::Bouncy, Purpose::Open),
        (Motion::Calm, Purpose::Open),
        (Motion::Calm, Purpose::Close),
        (Motion::Calm, Purpose::Quick),
    ];

    /// A spring that leaves 0 for `target` at `start`.
    fn moving(motion: Motion, purpose: Purpose, target: f64, start: Instant) -> Spring {
        let mut spring = Spring::new(0.0, motion, start);
        spring.retarget_for(purpose, target, start);
        spring
    }

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    fn highest(spring: &Spring, start: Instant) -> f64 {
        (0..1000)
            .map(|millis| spring.sample(after(start, millis)).position)
            .fold(0.0, f64::max)
    }

    #[test]
    fn movements_have_the_timing_of_the_design() {
        let cases = [
            (Motion::Calm, Purpose::Open, 171, 0.90),
            (Motion::Bouncy, Purpose::Close, 150, 0.90),
            (Motion::Bouncy, Purpose::Quick, 114, 0.90),
            (Motion::Bouncy, Purpose::Open, 229, 1.03),
        ];
        for (motion, purpose, millis, expected) in cases {
            let start = Instant::now();
            let spring = moving(motion, purpose, 200.0, start);
            let part = spring.sample(after(start, millis)).position / 200.0;
            assert!(
                (part - expected).abs() < 0.015,
                "{motion:?} {purpose:?} {part}"
            );
        }
    }

    #[test]
    fn bouncy_passes_its_target_by_eight_dip_at_most() {
        let start = Instant::now();
        for (travel, expected) in [(50.0, 4.0), (100.0, 8.0), (560.0, 8.0), (2000.0, 8.0)] {
            let spring = moving(Motion::Bouncy, Purpose::Open, travel, start);
            let overshoot = highest(&spring, start) - travel;
            assert!((overshoot - expected).abs() < 0.05, "{travel}: {overshoot}");
        }
    }

    #[test]
    fn a_reversed_movement_respects_the_overshoot_too() {
        let start = Instant::now();
        for millis in [30, 60, 90] {
            let mut spring = moving(Motion::Bouncy, Purpose::Open, 560.0, start);
            let closing = after(start, 400);
            spring.retarget_for(Purpose::Close, 0.0, closing);
            let opening = after(closing, millis);
            spring.retarget_for(Purpose::Open, 560.0, opening);
            assert!(highest(&spring, opening) <= 568.0, "{millis}");
        }
    }

    #[test]
    fn a_progress_moves_like_the_distance_it_stands_for() {
        let start = Instant::now();
        let distance = moving(Motion::Bouncy, Purpose::Open, 560.0, start);
        let mut progress = Spring::new(0.0, Motion::Bouncy, start).with_travel(Dip(560.0));
        progress.retarget(1.0, start);
        for millis in (0..1000).step_by(20) {
            let now = after(start, millis);
            let expected = distance.sample(now).position / 560.0;
            assert!(close(progress.sample(now).position, expected), "{millis}");
            assert_eq!(progress.is_settled(now), distance.is_settled(now));
        }
    }

    #[test]
    fn velocity_is_the_derivative_of_position() {
        let start = Instant::now();
        let step = Duration::from_micros(10);
        for (motion, purpose) in MOVES {
            let spring = moving(motion, purpose, 100.0, start);
            for millis in [20, 90, 150] {
                let now = after(start, millis);
                let (before, after) = (spring.sample(now), spring.sample(now + 2 * step));
                let rise = after.position - before.position;
                let slope = rise / (2.0 * step.as_secs_f64());
                let error = (slope - spring.sample(now + step).velocity).abs();
                assert!(error < 0.1, "{motion:?} {purpose:?} {millis}");
            }
        }
    }

    #[test]
    fn retarget_midway_keeps_position_and_velocity() {
        let start = Instant::now();
        let now = after(start, 60);
        for (motion, purpose) in MOVES {
            let mut spring = moving(motion, purpose, 100.0, start);
            let before = spring.sample(now);
            spring.retarget_for(Purpose::Close, 0.0, now);
            let reversed = spring.sample(now);
            assert!(before.velocity > 100.0);
            assert!(close(before.position, reversed.position));
            assert!(close(before.velocity, reversed.velocity));
        }
    }

    #[test]
    fn a_spring_is_at_rest_only_when_it_is_near_and_slow() {
        let start = Instant::now();
        for (motion, purpose) in MOVES {
            let mut spring = moving(motion, purpose, 100.0, start);
            assert!(!spring.is_settled(start));
            let now = after(start, 60);
            let position = spring.sample(now).position;
            // Already on its new target, but still fast.
            spring.retarget(position, now);
            assert!(!spring.is_settled(now), "{motion:?} {purpose:?}");
            let end = after(now, 1000);
            assert!(spring.is_settled(end));
            assert!(close(spring.sample(end).position, position));
        }
    }

    #[test]
    fn off_jumps_to_the_target() {
        let start = Instant::now();
        let mut spring = moving(Motion::Bouncy, Purpose::Open, 10.0, start);
        spring.set_motion(Motion::Off, start);
        assert!(spring.is_settled(start));
        assert!(close(spring.sample(start).position, spring.target()));
    }
}
