//! The eight accents, each with a variant for the light style.

use crate::color::Rgba;
use crate::style::Scheme;
use crate::tokens;

choices! {
    /// The colour of the main action, of what is on, and of what the user sets.
    #[derive(Default)]
    Accent {
        Azure => "Azure",
        #[default]
        Teal => "Teal",
        Moss => "Moss",
        Amber => "Amber",
        Coral => "Coral",
        Rose => "Rose",
        Iris => "Iris",
        Chalk => "Chalk",
    }
}

impl Accent {
    #[must_use]
    pub const fn color(self, scheme: Scheme) -> Rgba {
        match scheme {
            Scheme::Dark => self.on_dark(),
            Scheme::Light => self.on_light(),
        }
    }

    /// The colour of text drawn on the accent.
    #[must_use]
    pub const fn ink(scheme: Scheme) -> Rgba {
        match scheme {
            Scheme::Dark => tokens::INK,
            Scheme::Light => Rgba::WHITE,
        }
    }

    pub(crate) const fn on_dark(self) -> Rgba {
        Rgba::hex(match self {
            Self::Azure => 0x5A_B4_FF,
            Self::Teal => 0x35_CD_B4,
            Self::Moss => 0x8C_CB_5E,
            Self::Amber => 0xF5_B8_3D,
            Self::Coral => 0xFF_8A_70,
            Self::Rose => 0xFF_85_AE,
            Self::Iris => 0xA9_9B_FF,
            Self::Chalk => 0xE4_E6_E9,
        })
    }

    pub(crate) const fn on_light(self) -> Rgba {
        Rgba::hex(match self {
            Self::Azure => 0x0A_5F_B4,
            Self::Teal => 0x0B_6E_60,
            Self::Moss => 0x3F_6B_1E,
            Self::Amber => 0x7F_56_00,
            Self::Coral => 0xAE_3A_20,
            Self::Rose => 0xAC_2A_5C,
            Self::Iris => 0x57_46_C0,
            Self::Chalk => 0x3A_3D_42,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Contrast;
    use crate::style::Style;

    #[test]
    fn accents_are_readable_in_every_style() {
        assert_eq!(Accent::ALL.len(), 8);
        for style in Style::ALL {
            let spec = style.spec();
            for accent in Accent::ALL {
                let color = accent.color(spec.scheme);
                assert!(
                    color.contrast(spec.body) >= Contrast::READABLE,
                    "{accent:?} {style:?}"
                );
            }
        }
    }

    #[test]
    fn text_is_readable_on_every_accent() {
        for scheme in [Scheme::Dark, Scheme::Light] {
            for accent in Accent::ALL {
                let contrast = Accent::ink(scheme).contrast(accent.color(scheme));
                assert!(contrast >= Contrast::READABLE, "{accent:?} {scheme:?}");
            }
        }
    }

    #[test]
    fn accents_are_readable_on_black() {
        for accent in Accent::ALL {
            let contrast = accent.on_dark().contrast(Rgba::BLACK);
            assert!(contrast >= Contrast::READABLE, "{accent:?}");
        }
    }
}
