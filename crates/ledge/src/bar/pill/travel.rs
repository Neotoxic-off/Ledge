//! How a pill goes along the bar: by itself, or in the hand of the user.

use std::time::Instant;

use ledge_core::spring::Motion;
use ledge_win::{Result, surface::Bounds};

use super::Pill;
use crate::bar::{
    layout::{EDGE_GAP, to_pixels},
    slide::Slide,
};

/// What moves a pill along the bar.
pub enum Travel {
    AtRest,
    Sliding(Slide),
    /// The user holds it.
    Held,
}

impl Pill {
    /// Follows the hand of the user, who moves the pill along the bar.
    pub fn hold_at(&mut self, left: i32) -> Result<()> {
        self.travel = Travel::Held;
        self.move_to(left)
    }

    /// The pill slides to its place at the next [`Pill::show_at`].
    pub fn let_go(&mut self) {
        self.travel = Travel::AtRest;
    }

    fn move_to(&mut self, left: i32) -> Result<()> {
        let place = Bounds {
            x: left,
            ..self.surface.bounds()
        };
        if place == self.surface.bounds() {
            return Ok(());
        }
        self.surface.place(place, self.surface.scale())
    }

    /// Moves a pill that slides. Returns true while it needs another frame.
    pub fn animate(&mut self, now: Instant) -> Result<bool> {
        let is_touched = self.animate_touch(now)?;
        let Travel::Sliding(slide) = &self.travel else {
            return Ok(is_touched);
        };
        let (position, target) = (slide.position(now), slide.target());
        if position.is_none() {
            self.travel = Travel::AtRest;
        }
        self.move_to(position.unwrap_or(target))?;
        Ok(is_touched || position.is_some())
    }

    /// Where the pill is now, on its way to `place`.
    pub(super) fn next_left(
        &mut self,
        place: Bounds,
        scale: f32,
        timing: (Motion, Instant),
    ) -> i32 {
        let current = self.surface.bounds();
        if !self.is_visible || current.y != place.y {
            self.travel = Travel::AtRest;
            return place.x;
        }
        let is_on_its_way = match &self.travel {
            Travel::Held => true,
            Travel::Sliding(slide) => slide.target() == place.x,
            Travel::AtRest => current.x == place.x,
        };
        if !is_on_its_way {
            let slide = Slide::new((current.x, place.x), scale, timing);
            self.travel = Travel::Sliding(slide);
        }
        current.x
    }

    /// Where the pill is on the screen, or where it is sliding to.
    pub fn resting_place(&self) -> Bounds {
        let window = self.surface.bounds();
        let margin = to_pixels(EDGE_GAP, self.surface.scale());
        let current = Bounds {
            y: window.y.saturating_add_unsigned(margin),
            height: window.height.saturating_sub(2 * margin),
            ..window
        };
        match &self.travel {
            Travel::Sliding(slide) => Bounds {
                x: slide.target(),
                ..current
            },
            Travel::AtRest | Travel::Held => current,
        }
    }
}
