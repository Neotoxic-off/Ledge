//! Rectangles and colours, in the units the views use.

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};

/// A rectangle in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[must_use]
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The rectangle with `margin` removed from every side, never negative.
    #[must_use]
    pub fn inset(self, margin: f32) -> Self {
        Self::new(
            self.x + margin,
            self.y + margin,
            (self.width - 2.0 * margin).max(0.0),
            (self.height - 2.0 * margin).max(0.0),
        )
    }

    pub(super) fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
}

/// Straight (not premultiplied) colour, each channel from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);

    #[must_use]
    pub const fn new(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// An opaque colour from its three bytes, as written in the design.
    #[must_use]
    pub const fn from_rgb(red: u8, green: u8, blue: u8) -> Self {
        const FULL: f32 = 255.0;
        Self::new(
            red as f32 / FULL,
            green as f32 / FULL,
            blue as f32 / FULL,
            1.0,
        )
    }

    #[must_use]
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }

    /// The colour on the way to another one, from 0, this one, to 1, the other one.
    #[must_use]
    pub fn towards(self, other: Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| (to - from).mul_add(part, from).clamp(0.0, 1.0);
        Self::new(
            mix(self.red, other.red),
            mix(self.green, other.green),
            mix(self.blue, other.blue),
            mix(self.alpha, other.alpha),
        )
    }

    pub(super) fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.red,
            g: self.green,
            b: self.blue,
            a: self.alpha,
        }
    }
}

/// Rounds a size in pixels up to a whole number, so that nothing is cut. Limited to 65,536.
#[must_use]
pub fn whole_pixels(size: f32) -> u32 {
    if size <= 0.0 {
        return 0;
    }
    // Sets each bit that keeps the value below `size`: the next integer is the ceiling.
    let below = (0..u16::BITS).rev().fold(0_u16, |value, bit| {
        let candidate = value | (1 << bit);
        if f32::from(candidate) < size {
            candidate
        } else {
            value
        }
    });
    u32::from(below) + 1
}

/// Exact for every coordinate a surface can have.
pub(crate) fn to_f32(value: i32) -> f32 {
    i16::try_from(value).map_or(f32::from(i16::MAX), f32::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_pixels_rounds_up_and_stays_in_range() {
        let sizes = [-1.0, 0.0, 0.2, 1.0, 40.0, 40.1, 1.0e9];
        assert_eq!(sizes.map(whole_pixels), [0, 0, 1, 1, 40, 41, 65_536]);
    }
}
