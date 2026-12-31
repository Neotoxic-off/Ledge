//! The text roles, from section 3 of `docs/DESIGN.md`.

use crate::tokens::Dip;

/// Weight of a font, from 1 to 999.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontWeight(pub u16);

impl FontWeight {
    pub const REGULAR: Self = Self(400);
    pub const SEMIBOLD: Self = Self(600);
    pub const BOLD: Self = Self(700);
}

/// Letter spacing, as a part of the size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tracking(pub f32);

const DISPLAY: &str = "Segoe UI Variable Display";
const TEXT: &str = "Segoe UI Variable Text";
const SMALL: &str = "Segoe UI Variable Small";
const NORMAL: Tracking = Tracking(0.0);
const TIGHT: Tracking = Tracking(-0.01);

/// Everything needed to draw a text, except its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeRole {
    pub family: &'static str,
    pub size: Dip,
    pub line_height: Dip,
    pub weight: FontWeight,
    pub tracking: Tracking,
}

pub const FIGURE_EXTRA_LARGE: TypeRole = TypeRole {
    family: DISPLAY,
    size: Dip(56.0),
    line_height: Dip(60.0),
    weight: FontWeight::SEMIBOLD,
    tracking: TIGHT,
};
pub const FIGURE_LARGE: TypeRole = TypeRole {
    size: Dip(32.0),
    line_height: Dip(36.0),
    ..FIGURE_EXTRA_LARGE
};
pub const TITLE: TypeRole = TypeRole {
    size: Dip(20.0),
    line_height: Dip(26.0),
    tracking: NORMAL,
    ..FIGURE_EXTRA_LARGE
};
pub const BODY: TypeRole = TypeRole {
    family: TEXT,
    size: Dip(14.0),
    line_height: Dip(20.0),
    weight: FontWeight::REGULAR,
    tracking: NORMAL,
};
pub const BODY_STRONG: TypeRole = TypeRole {
    weight: FontWeight::SEMIBOLD,
    ..BODY
};
/// The date in the bar.
pub const LABEL: TypeRole = TypeRole {
    size: Dip(13.0),
    line_height: Dip(18.0),
    ..BODY
};
/// The time and the values in the bar.
pub const LABEL_STRONG: TypeRole = TypeRole {
    weight: FontWeight::SEMIBOLD,
    ..LABEL
};
pub const CAPTION: TypeRole = TypeRole {
    family: SMALL,
    size: Dip(12.0),
    line_height: Dip(16.0),
    ..BODY
};
/// The only text smaller than a caption.
pub const BADGE: TypeRole = TypeRole {
    size: Dip(11.0),
    weight: FontWeight::BOLD,
    ..CAPTION
};
