//! The styles, from section 4 of `docs/DESIGN.md`. How each one draws its controls belongs to the UI.

mod gallery;

pub use gallery::{GalleryStyle, InvalidStyle, read_gallery};

use crate::accent::Accent;
use crate::color::Rgba;
use crate::settings::Opacity;
use crate::tokens::{self, Dip};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Dark,
    Light,
}

/// What separates two rows of a list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowSpacing {
    Gap(Dip),
    /// Rows share an outline of this width.
    SharedOutline(Dip),
}

/// The colours of what goes wrong or right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateColors {
    pub danger: Rgba,
    pub ok: Rgba,
    pub warn: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleSpec {
    pub scheme: Scheme,
    pub body: Rgba,
    /// `None` when rows have no fill of their own.
    pub row: Option<Rgba>,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub states: StateColors,
    pub body_radius: Dip,
    pub control_radius: Dip,
    pub row_spacing: RowSpacing,
    /// The least opacity that keeps every text readable over a white or a black screen.
    pub clearest: Opacity,
}

choices! {
    /// How the bar and the panels are drawn. The bar has one; a panel may have another.
    #[derive(Default)]
    Style {
        /// Clear sheets with a bright rim, over the blurred screen.
        #[default]
        Glass => "Glass",
        /// Shelves: every row rests on its floor.
        Strata => "Strata",
        /// A moving ruler under a fixed index.
        Vernier => "Vernier",
        /// A cool white account sheet, the only light style.
        Ledger => "Ledger",
        /// A street plate with a thick outline.
        Enamel => "Enamel",
        /// State is line density, not colour.
        Hatch => "Hatch",
        /// Physical keys with travel.
        Keybed => "Keybed",
        /// Maximum legibility: the figure is the control.
        Beacon => "Beacon",
    }
}

const DARK_STATES: StateColors = StateColors {
    danger: tokens::DANGER,
    ok: tokens::OK,
    warn: tokens::WARN,
};
const LIGHT_STATES: StateColors = StateColors {
    danger: tokens::DANGER_ON_LIGHT,
    ok: Accent::Moss.on_light(),
    warn: Accent::Amber.on_light(),
};

const GLASS: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x17_19_1F),
    row: Some(Rgba::WHITE.with_alpha(0x14)),
    text: Rgba::hex(0xF7_F8_FA),
    text_secondary: Rgba::hex(0xC4_C8_D0),
    states: DARK_STATES,
    body_radius: Dip(24.0),
    control_radius: Dip(14.0),
    row_spacing: RowSpacing::Gap(Dip(6.0)),
    clearest: Opacity::VEILED,
};

const STRATA: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x10_12_14),
    row: Some(Rgba::hex(0x1B_1E_22)),
    text: Rgba::hex(0xF4_F5_F6),
    text_secondary: Rgba::hex(0xB9_BE_C5),
    states: DARK_STATES,
    body_radius: Dip(20.0),
    control_radius: Dip(12.0),
    row_spacing: RowSpacing::Gap(Dip(2.0)),
    clearest: Opacity::VEILED,
};

const VERNIER: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x0A_0B_0C),
    row: None,
    text: Rgba::hex(0xED_EF_F1),
    text_secondary: Rgba::hex(0xA7_AD_B5),
    states: DARK_STATES,
    body_radius: Dip(12.0),
    control_radius: Dip(0.0),
    row_spacing: RowSpacing::Gap(Dip(0.0)),
    clearest: Opacity::VEILED,
};

const LEDGER: StyleSpec = StyleSpec {
    scheme: Scheme::Light,
    body: Rgba::hex(0xEC_EF_F2),
    row: Some(Rgba::WHITE),
    text: Rgba::hex(0x17_19_1C),
    text_secondary: Rgba::hex(0x4F_56_5F),
    states: LIGHT_STATES,
    body_radius: Dip(8.0),
    control_radius: Dip(2.0),
    row_spacing: RowSpacing::Gap(Dip(0.0)),
    clearest: Opacity::NEARLY_OPAQUE,
};

const ENAMEL: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x14_16_1A),
    row: Some(Rgba::hex(0x25_29_30)),
    text: Rgba::WHITE,
    text_secondary: Rgba::hex(0xC3_C8_D0),
    states: DARK_STATES,
    body_radius: Dip(16.0),
    control_radius: Dip(8.0),
    row_spacing: RowSpacing::SharedOutline(Dip(2.0)),
    clearest: Opacity::VEILED,
};

const HATCH: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x0F_11_13),
    row: None,
    text: Rgba::hex(0xF1_F2_F4),
    text_secondary: Rgba::hex(0xAE_B4_BC),
    states: DARK_STATES,
    body_radius: Dip(4.0),
    control_radius: Dip(0.0),
    row_spacing: RowSpacing::Gap(Dip(8.0)),
    clearest: Opacity::VEILED,
};

const KEYBED: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::hex(0x1A_1C_1F),
    row: Some(Rgba::rgb(0x2A, 0x2D, 0x32)),
    text: Rgba::hex(0xF6_F6_F7),
    text_secondary: Rgba::hex(0xC2_C6_CC),
    states: DARK_STATES,
    body_radius: Dip(18.0),
    control_radius: Dip(8.0),
    row_spacing: RowSpacing::Gap(Dip(4.0)),
    clearest: Opacity::VEILED,
};

const BEACON: StyleSpec = StyleSpec {
    scheme: Scheme::Dark,
    body: Rgba::BLACK,
    row: None,
    text: Rgba::WHITE,
    text_secondary: Rgba::hex(0xD0_D0_D0),
    states: DARK_STATES,
    body_radius: Dip(24.0),
    control_radius: Dip(0.0),
    row_spacing: RowSpacing::Gap(Dip(12.0)),
    clearest: Opacity::VEILED,
};

impl StyleSpec {
    /// The fill of a control: rows and controls share it.
    #[must_use]
    pub fn control(&self) -> Rgba {
        self.row.unwrap_or(tokens::CONTROL)
    }

    /// For units, time stamps and placeholders.
    #[must_use]
    pub const fn text_faint(&self) -> Rgba {
        match self.scheme {
            Scheme::Dark => tokens::TEXT_FAINT,
            Scheme::Light => self.text_secondary,
        }
    }

    /// The outline of a control.
    #[must_use]
    pub const fn edge(&self) -> Rgba {
        match self.scheme {
            Scheme::Dark => tokens::EDGE,
            Scheme::Light => tokens::EDGE_ON_LIGHT,
        }
    }

    /// The empty part of a progress line, drawn over the body or a control.
    #[must_use]
    pub const fn track(&self) -> Rgba {
        self.text.with_alpha(tokens::TRACK_ALPHA)
    }
}

impl Style {
    #[must_use]
    pub const fn spec(self) -> StyleSpec {
        match self {
            Self::Glass => GLASS,
            Self::Strata => STRATA,
            Self::Vernier => VERNIER,
            Self::Ledger => LEDGER,
            Self::Enamel => ENAMEL,
            Self::Hatch => HATCH,
            Self::Keybed => KEYBED,
            Self::Beacon => BEACON,
        }
    }
}

#[cfg(test)]
mod contrast;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Contrast;

    /// Contrast of the text on a row, as measured in the design.
    const ON_ROW: [(Style, f64); 8] = [
        (Style::Glass, 13.3),
        (Style::Strata, 15.3),
        (Style::Vernier, 17.1),
        (Style::Ledger, 17.6),
        (Style::Enamel, 14.6),
        (Style::Hatch, 16.9),
        (Style::Keybed, 12.8),
        (Style::Beacon, 21.0),
    ];

    #[test]
    fn styles_have_the_contrast_of_the_design() {
        assert_eq!(ON_ROW.len(), Style::ALL.len());
        for (style, expected) in ON_ROW {
            let spec = style.spec();
            let contrast = spec
                .text
                .contrast(spec.row.unwrap_or(spec.body).over(spec.body));
            assert!(
                (contrast.0 - expected).abs() < 0.1,
                "{style:?}: {contrast:?}"
            );
        }
    }

    #[test]
    fn every_text_is_readable_on_the_body_and_the_rows() {
        for style in Style::ALL {
            let spec = style.spec();
            let states = [spec.states.danger, spec.states.ok, spec.states.warn];
            for surface in [spec.body, spec.row.unwrap_or(spec.body).over(spec.body)] {
                for text in [spec.text, spec.text_secondary].into_iter().chain(states) {
                    let contrast = text.contrast(surface);
                    assert!(
                        contrast >= Contrast::READABLE,
                        "{style:?} {text:?} {contrast:?}"
                    );
                }
            }
        }
    }
}
