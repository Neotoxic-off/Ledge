//! The position of a list that is taller than its place.

use std::cell::RefCell;

use ledge_core::spring::Spring;

use super::Motions;

/// Distance of one notch of the wheel.
const STEP: f32 = 56.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Scroll {
    offset: f32,
    /// Heights of the last drawing.
    visible: f32,
    content: f32,
    /// Where the list is seen, on its way to the offset. `None` until it is drawn.
    shown: Option<Spring>,
}

/// Two lists at the same offset are the same, even while one still slides.
impl PartialEq for Scroll {
    fn eq(&self, other: &Self) -> bool {
        (self.offset, self.visible, self.content) == (other.offset, other.visible, other.content)
    }
}

impl Scroll {
    pub const fn offset(self) -> f32 {
        self.offset
    }

    /// Where the list is seen in this drawing.
    pub fn slide(&mut self, motions: Option<&RefCell<Motions>>) -> f32 {
        let Some(motions) = motions else {
            return self.offset;
        };
        motions.borrow_mut().scrolled(&mut self.shown, self.offset)
    }

    /// Takes the heights of the drawing in progress and keeps the offset inside them.
    pub fn fit(&mut self, visible: f32, content: f32) {
        self.visible = visible;
        self.content = content;
        self.offset = self.offset.clamp(0.0, self.limit());
    }

    /// Turns the wheel; positive steps go up. Returns true when the list moved.
    pub fn turn(&mut self, steps: f32) -> bool {
        let offset = (self.offset - steps * STEP).clamp(0.0, self.limit());
        let has_moved = (offset - self.offset).abs() > f32::EPSILON;
        self.offset = offset;
        has_moved
    }

    /// Moves as little as possible to show a part of the content. Returns true when it moved.
    pub fn reveal(&mut self, top: f32, height: f32) -> bool {
        let before = self.offset;
        if top < self.offset {
            self.offset = top;
        } else if top + height > self.offset + self.visible {
            self.offset = top + height - self.visible;
        }
        self.offset = self.offset.clamp(0.0, self.limit());
        (self.offset - before).abs() > f32::EPSILON
    }

    /// The top and height of the thumb, from 0 to 1. `None` when everything is visible.
    pub fn thumb(self, shown: f32) -> Option<(f32, f32)> {
        (self.limit() > 0.0).then(|| (shown / self.content, self.visible / self.content))
    }

    fn limit(self) -> f32 {
        (self.content - self.visible).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll() -> Scroll {
        let mut scroll = Scroll::default();
        scroll.fit(100.0, 400.0);
        scroll
    }

    #[test]
    fn turn_stops_at_both_ends() {
        let mut scroll = scroll();
        assert!(!scroll.turn(1.0));
        assert!(scroll.turn(-1.0));
        assert_eq!(scroll.offset(), STEP);
        assert!(scroll.turn(-100.0));
        assert_eq!(scroll.offset(), 300.0);
        assert!(!scroll.turn(-1.0));
    }

    #[test]
    fn reveal_moves_only_when_needed() {
        let mut scroll = scroll();
        assert!(!scroll.reveal(20.0, 50.0));
        assert!(scroll.reveal(120.0, 40.0));
        assert_eq!(scroll.offset(), 60.0);
        assert!(scroll.reveal(10.0, 40.0));
        assert_eq!(scroll.offset(), 10.0);
    }

    #[test]
    fn a_shorter_content_brings_the_offset_back() {
        let mut scroll = scroll();
        scroll.turn(-100.0);
        scroll.fit(100.0, 150.0);
        assert_eq!(scroll.offset(), 50.0);
        scroll.fit(100.0, 80.0);
        assert_eq!((scroll.offset(), scroll.thumb(0.0)), (0.0, None));
    }
}
