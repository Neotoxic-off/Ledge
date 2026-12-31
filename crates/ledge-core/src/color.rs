//! Colours, and whether they can be read on each other.

use serde::{Deserialize, Serialize};

const MAX_CHANNEL: u8 = 255;

/// A colour with straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// WCAG contrast ratio, from 1 to 21.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Contrast(pub f64);

impl Contrast {
    /// The least for text.
    pub const READABLE: Self = Self(4.5);
    /// The least for the outline of a control.
    pub const VISIBLE: Self = Self(3.0);
}

impl Rgba {
    pub const BLACK: Self = Self::hex(0x00_0000);
    pub const WHITE: Self = Self::hex(0xFF_FFFF);

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            a: MAX_CHANNEL,
        }
    }

    /// An opaque colour written like `#0C0D0F` in the design.
    pub(crate) const fn hex(code: u32) -> Self {
        let [_, r, g, b] = code.to_be_bytes();
        Self::rgb(r, g, b)
    }

    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// The opaque colour seen when this one is drawn over `background`, which is opaque.
    #[must_use]
    pub fn over(self, background: Self) -> Self {
        let mix = |front: u8, back: u8| {
            let alpha = u32::from(self.a);
            let full = u32::from(MAX_CHANNEL);
            let sum = u32::from(front) * alpha + u32::from(back) * (full - alpha);
            u8::try_from((sum + full / 2) / full).unwrap_or(MAX_CHANNEL)
        };
        Self::rgb(
            mix(self.r, background.r),
            mix(self.g, background.g),
            mix(self.b, background.b),
        )
    }

    /// The contrast between two opaque colours.
    #[must_use]
    pub fn contrast(self, other: Self) -> Contrast {
        const FLARE: f64 = 0.05;
        let (left, right) = (self.luminance(), other.luminance());
        Contrast((left.max(right) + FLARE) / (left.min(right) + FLARE))
    }

    /// Relative luminance, with the constants of WCAG 2.
    fn luminance(self) -> f64 {
        let linear = |channel: u8| {
            let value = f64::from(channel) / f64::from(MAX_CHANNEL);
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::close;

    #[test]
    fn hex_reads_the_channels_in_order() {
        assert_eq!(Rgba::hex(0x0C_0D_0F), Rgba::rgb(12, 13, 15));
    }

    #[test]
    fn contrast_follows_wcag() {
        assert!(close(Rgba::WHITE.contrast(Rgba::BLACK).0, 21.0));
        assert!(close(Rgba::WHITE.contrast(Rgba::WHITE).0, 1.0));
    }

    #[test]
    fn over_mixes_with_the_background() {
        let half = Rgba::BLACK.with_alpha(128);
        assert_eq!(half.over(Rgba::WHITE), Rgba::rgb(127, 127, 127));
        assert_eq!(Rgba::BLACK.over(Rgba::WHITE), Rgba::BLACK);
        assert_eq!(Rgba::BLACK.with_alpha(0).over(Rgba::WHITE), Rgba::WHITE);
    }
}
