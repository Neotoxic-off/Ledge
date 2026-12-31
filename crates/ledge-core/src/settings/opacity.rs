//! Opacity of the panels, bounded so that text stays readable over anything.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::color::Rgba;
use crate::style::StyleSpec;

const FULL_PERCENT: u8 = 100;

/// How much a panel hides what is behind it, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Opacity(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the opacity goes from {} to 100", Opacity::MIN.0)]
pub struct InvalidOpacity;

impl Opacity {
    pub const MIN: Self = Self::CLEAR;
    /// Enough for the light texts of the glass style.
    pub(crate) const CLEAR: Self = Self(72);
    /// The iris accent on the keybed style, over white, needs this.
    pub(crate) const VEILED: Self = Self(86);
    pub const OPAQUE: Self = Self(FULL_PERCENT);
    /// The accents of the light style have less contrast to spare.
    pub(crate) const NEARLY_OPAQUE: Self = Self(95);

    /// The nearest accepted opacity, for a slider.
    #[must_use]
    pub fn clamped(percent: u8) -> Self {
        Self(percent).clamp(Self::MIN, Self::OPAQUE)
    }

    #[must_use]
    pub const fn percent(self) -> u8 {
        self.0
    }

    /// The body colour of a panel, more opaque than asked when the style needs it to be read.
    #[must_use]
    pub fn body_color(self, style: &StyleSpec) -> Rgba {
        let readable = self.max(style.clearest);
        let alpha = u16::from(style.body.a) * u16::from(readable.0) / u16::from(FULL_PERCENT);
        style
            .body
            .with_alpha(u8::try_from(alpha).unwrap_or(style.body.a))
    }
}

impl Default for Opacity {
    fn default() -> Self {
        Self::CLEAR
    }
}

impl TryFrom<u8> for Opacity {
    type Error = InvalidOpacity;

    fn try_from(percent: u8) -> Result<Self, InvalidOpacity> {
        let opacity = Self::clamped(percent);
        (opacity.0 == percent)
            .then_some(opacity)
            .ok_or(InvalidOpacity)
    }
}

impl From<Opacity> for u8 {
    fn from(opacity: Opacity) -> Self {
        opacity.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accent::Accent;
    use crate::color::Contrast;
    use crate::style::Style;

    #[test]
    fn text_stays_readable_at_the_lowest_opacity() {
        for style in Style::ALL {
            let spec = style.spec();
            let accents = Accent::ALL.iter().map(|accent| accent.color(spec.scheme));
            let texts = [spec.text, spec.text_secondary];
            // On clear glass, signs and placeholders need less than a text.
            let for_signs = match style {
                Style::Glass => Contrast::VISIBLE,
                _ => Contrast::READABLE,
            };
            let wanted: Vec<(Rgba, Contrast)> = accents
                .chain([spec.text_faint()])
                .map(|sign| (sign, for_signs))
                .chain(texts.map(|text| (text, Contrast::READABLE)))
                .collect();
            for behind in [Rgba::BLACK, Rgba::WHITE] {
                let body = Opacity::MIN.body_color(&spec).over(behind);
                for &(text, least) in &wanted {
                    let contrast = text.contrast(body);
                    assert!(contrast >= least, "{style:?} {text:?} {contrast:?}");
                }
            }
        }
    }

    #[test]
    fn opacity_is_bounded() {
        assert_eq!(Opacity::clamped(0), Opacity::MIN);
        assert_eq!(Opacity::clamped(200), Opacity::OPAQUE);
        assert_eq!(Opacity::try_from(71), Err(InvalidOpacity));
        assert_eq!(Opacity::try_from(90).map(Opacity::percent), Ok(90));
        let strata = Style::Strata.spec();
        assert_eq!(Opacity::OPAQUE.body_color(&strata), strata.body);
    }
}
