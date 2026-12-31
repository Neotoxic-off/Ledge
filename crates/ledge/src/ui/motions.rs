//! What slides between two drawings of a view, so that nothing jumps.

use std::{collections::HashMap, time::Instant};

use ledge_core::spring::{Motion, Purpose, Spring};
use ledge_win::canvas::Rect;

use crate::panel::to_single;

/// A light weaker than this is out of sight: the next one starts in its own place.
const FAINT: f64 = 0.05;
/// Distances are converted in this unit, to a tenth of a point.
const FAR: f32 = 1000.0;

/// The light under the pointer: its place and the radius of its corners.
pub type Light = (Rect, f32);

/// The springs of a view. A drawing asks for the present state of each thing that changed.
pub struct Motions {
    motion: Motion,
    /// The moment of the drawing in progress.
    now: Instant,
    values: HashMap<Moving, Value>,
    /// The light as it was last drawn.
    light: Option<Light>,
    /// Where the light comes from, when it goes from one control to another.
    origin: Option<Light>,
    /// From 0 at the origin to 1 on the control that is pointed at.
    glide: Spring,
    /// From 0 when nothing is pointed at to 1.
    glow: Spring,
    /// The drawing in progress has put the light on a control.
    is_lit: bool,
    is_moving: bool,
}

/// Something whose value slides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Moving {
    /// A control that is on or off, by its number.
    Switch(usize),
    /// A length in a list, by its row.
    Length(usize),
}

struct Value {
    /// Another place means another thing.
    area: Rect,
    spring: Spring,
}

impl Motions {
    pub fn new(now: Instant) -> Self {
        Self {
            motion: Motion::Off,
            now,
            values: HashMap::new(),
            light: None,
            origin: None,
            glide: Spring::new(1.0, Motion::Off, now),
            glow: Spring::new(0.0, Motion::Off, now),
            is_lit: false,
            is_moving: false,
        }
    }

    pub fn set_motion(&mut self, motion: Motion, now: Instant) {
        self.motion = motion;
        self.glide.set_motion(motion, now);
        self.glow.set_motion(motion, now);
    }

    /// A new drawing starts.
    pub const fn begin(&mut self, now: Instant) {
        self.now = now;
        self.is_lit = false;
        self.is_moving = false;
    }

    /// The pointer went to another control, or to none.
    pub fn point(&mut self, is_on_control: bool, now: Instant) {
        if is_on_control {
            let is_visible = self.glow.sample(now).position > FAINT;
            self.origin = self.light.filter(|_| is_visible);
            self.glide = Spring::new(0.0, self.motion, now);
            self.glide.retarget_for(Purpose::Quick, 1.0, now);
        }
        let strength = if is_on_control { 1.0 } else { 0.0 };
        self.glow.retarget_for(Purpose::Quick, strength, now);
    }

    /// The strength of the light, from 0 to 1.
    pub fn glow(&self) -> f32 {
        to_single(self.glow.sample(self.now).position)
    }

    /// Where the light is now, on its way to the control that is pointed at.
    pub fn light_to(&mut self, target: Light) -> Light {
        let part = to_single(self.glide.sample(self.now).position);
        let light = self
            .origin
            .map_or(target, |origin| between(origin, target, part));
        self.light = Some(light);
        self.is_lit = true;
        light
    }

    /// The light that fades where it was, once nothing is pointed at.
    pub fn leaving_light(&self) -> Option<Light> {
        self.light.filter(|_| !self.is_lit)
    }

    /// Where a value from 0 to 1 is on its way to `goal`.
    pub fn eased(&mut self, moving: Moving, area: Rect, goal: f32) -> f32 {
        let (now, motion) = (self.now, self.motion);
        let goal = f64::from(goal);
        let fresh = || Value {
            area,
            spring: Spring::new(goal, motion, now),
        };
        let known = self.values.entry(moving).or_insert_with(fresh);
        if known.area != area {
            *known = fresh();
        }
        follow(&mut known.spring, goal, now);
        self.is_moving |= !known.spring.is_settled(now);
        to_single(known.spring.sample(now).position)
    }

    /// Where a list stands on its way to `offset`. A list that was never drawn is there already.
    pub fn scrolled(&mut self, spring: &mut Option<Spring>, offset: f32) -> f32 {
        let goal = f64::from(offset);
        let known = spring.get_or_insert_with(|| Spring::new(goal, self.motion, self.now));
        follow(known, goal, self.now);
        self.is_moving |= !known.is_settled(self.now);
        let left = known.sample(self.now).position - goal;
        to_single(left / f64::from(FAR)).mul_add(FAR, offset)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_moving || !self.glow.is_settled(now) || !self.glide.is_settled(now)
    }
}

/// Starts a movement only when the goal changed.
fn follow(spring: &mut Spring, goal: f64, now: Instant) {
    if (spring.target() - goal).abs() > f64::EPSILON {
        spring.retarget_for(Purpose::Quick, goal, now);
    }
}

fn between((from, from_radius): Light, (to, to_radius): Light, part: f32) -> Light {
    let mix = |start: f32, end: f32| (end - start).mul_add(part, start);
    let area = Rect::new(
        mix(from.x, to.x),
        mix(from.y, to.y),
        mix(from.width, to.width),
        mix(from.height, to.height),
    );
    (area, mix(from_radius, to_radius))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const SWITCH: Moving = Moving::Switch(0);
    const ROW: Rect = Rect::new(0.0, 0.0, 100.0, 40.0);
    const NEXT: Rect = Rect::new(0.0, 40.0, 100.0, 40.0);
    const SHORT: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(5);

    fn moving(start: Instant) -> Motions {
        let mut motions = Motions::new(start);
        motions.set_motion(Motion::Calm, start);
        motions
    }

    #[test]
    fn a_switch_slides_only_when_it_changes() {
        let start = Instant::now();
        let mut motions = moving(start);
        assert_eq!(motions.eased(SWITCH, ROW, 0.0), 0.0);
        assert!(!motions.is_moving(start));
        motions.eased(SWITCH, ROW, 1.0);
        motions.begin(start + SHORT);
        let part = motions.eased(SWITCH, ROW, 1.0);
        assert!(0.0 < part && part < 1.0);
        assert!(motions.is_moving(start + SHORT));
        motions.begin(start + LONG);
        assert_eq!(motions.eased(SWITCH, ROW, 1.0), 1.0);
        assert!(!motions.is_moving(start + LONG));
    }

    #[test]
    fn another_control_with_the_same_number_does_not_slide() {
        let mut motions = moving(Instant::now());
        motions.eased(SWITCH, ROW, 0.0);
        assert_eq!(motions.eased(SWITCH, NEXT, 1.0), 1.0);
    }

    #[test]
    fn the_light_glides_between_controls_and_fades_when_it_leaves() {
        let start = Instant::now();
        let mut motions = moving(start);
        motions.point(true, start);
        assert_eq!(motions.light_to((ROW, 8.0)).0, ROW);
        let later = start + LONG;
        motions.begin(later);
        motions.light_to((ROW, 8.0));
        motions.point(true, later);
        motions.begin(later + SHORT);
        let (area, _) = motions.light_to((NEXT, 8.0));
        assert!(ROW.y < area.y && area.y < NEXT.y);
        assert_eq!(motions.leaving_light(), None);
        motions.point(false, later + SHORT);
        motions.begin(later + SHORT);
        assert_eq!(motions.leaving_light(), Some((area, 8.0)));
        motions.begin(later + LONG);
        assert_eq!(motions.glow(), 0.0);
    }

    #[test]
    fn a_list_slides_to_its_offset_and_stands_there_at_first() {
        let start = Instant::now();
        let (mut motions, mut spring) = (moving(start), None);
        assert_eq!(motions.scrolled(&mut spring, 30.0), 30.0);
        motions.scrolled(&mut spring, 90.0);
        motions.begin(start + SHORT);
        let shown = motions.scrolled(&mut spring, 90.0);
        assert!(30.0 < shown && shown < 90.0);
    }

    #[test]
    fn nothing_slides_without_motion() {
        let mut motions = Motions::new(Instant::now());
        motions.eased(SWITCH, ROW, 0.0);
        assert_eq!(motions.eased(SWITCH, ROW, 1.0), 1.0);
    }
}
