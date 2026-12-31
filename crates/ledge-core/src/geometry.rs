//! Rectangles in physical pixels.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub const fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    #[must_use]
    pub const fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }

    #[must_use]
    pub const fn is_portrait(self) -> bool {
        self.height > self.width
    }

    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

/// Brings a computed coordinate back to 32 bits.
pub(crate) fn to_pixels(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_that_only_touch_do_not_intersect() {
        let left = Rect::new(0, 0, 10, 10);
        assert!(!left.intersects(Rect::new(10, 0, 10, 10)));
        assert!(left.intersects(Rect::new(9, 9, 10, 10)));
        assert!(left.contains(Rect::new(1, 1, 9, 9)));
        assert!(!left.contains(Rect::new(1, 1, 10, 9)));
        assert_eq!(to_pixels(i64::MIN), i32::MIN);
        assert_eq!(to_pixels(i64::MAX), i32::MAX);
    }
}
