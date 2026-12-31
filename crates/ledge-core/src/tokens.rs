//! Values shared by every style, from section 3 of `docs/DESIGN.md`, and the measures of the bar from section 2.

use crate::color::Rgba;

/// A length at 100% scale, in dip.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Dip(pub f32);

/// The bar and the body of a panel.
pub const BODY: Rgba = Rgba::hex(0x0C_0D_0F);
pub const ROW: Rgba = Rgba::hex(0x17_19_1C);
/// A control, or a row that is hovered or selected.
pub const CONTROL: Rgba = Rgba::hex(0x23_26_2A);
/// A pressed control, or the track of a slider.
pub const PRESSED: Rgba = Rgba::hex(0x30_34_3A);

pub const TEXT: Rgba = Rgba::hex(0xF4_F5_F6);
pub const TEXT_SECONDARY: Rgba = Rgba::hex(0xB9_BE_C5);
/// Only for units, time stamps and placeholders, on dark surfaces.
pub const TEXT_FAINT: Rgba = Rgba::hex(0xA3_A9_B2);
/// Text on an accent of a dark style.
pub const INK: Rgba = BODY;

/// Decoration, never the only edge of a control.
pub const LINE: Rgba = Rgba::hex(0x30_34_3A);
/// Outline of a control, on dark surfaces.
pub const EDGE: Rgba = Rgba::hex(0x82_8B_96);
pub(crate) const EDGE_ON_LIGHT: Rgba = Rgba::hex(0x6F_78_83);
/// Inner outline of the pills and of the panels: white at 10%.
pub const OUTER_EDGE: Rgba = Rgba::WHITE.with_alpha(26);

/// How much of the text colour covers a control under the pointer: 8%.
pub const HOVER_ALPHA: u8 = 20;
/// How much of the text colour makes the empty part of a progress line: 16%.
pub const TRACK_ALPHA: u8 = 41;
/// How much of the warning colour lies under an app that asks for attention: 16%.
pub const ASKING_ALPHA: u8 = 41;

/// Always shown with a glyph and a word.
pub const DANGER: Rgba = Rgba::hex(0xFF_5C_52);
pub const OK: Rgba = Rgba::hex(0x3E_CF_7A);
pub const WARN: Rgba = Rgba::hex(0xFF_B0_2E);
pub(crate) const DANGER_ON_LIGHT: Rgba = Rgba::hex(0xC9_30_2C);

/// A shadow drawn in advance in a bitmap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub offset_y: Dip,
    pub blur: Dip,
    pub color: Rgba,
}

pub const BODY_SHADOW: Shadow = Shadow {
    offset_y: Dip(8.0),
    blur: Dip(24.0),
    color: Rgba::BLACK.with_alpha(92),
};
/// Under a menu or a dragged item.
pub const RAISED_SHADOW: Shadow = Shadow {
    offset_y: Dip(12.0),
    blur: Dip(32.0),
    color: Rgba::BLACK.with_alpha(112),
};

/// Space the bar takes from the screen.
pub const BAR_RESERVED_HEIGHT: Dip = Dip(52.0);
pub const PILL_HEIGHT: Dip = Dip(40.0);
pub const PILL_RADIUS: Dip = Dip(20.0);
pub const PILL_PADDING: Dip = Dip(4.0);
pub const PILL_GAP: Dip = Dip(8.0);
pub const BAR_SIDE_MARGIN: Dip = Dip(8.0);

pub const PANEL_PADDING: Dip = Dip(16.0);
pub const GAP: Dip = Dip(8.0);
pub const GROUP_GAP: Dip = Dip(12.0);
pub const ROW_HEIGHT: Dip = Dip(44.0);
pub const TWO_LINE_ROW_HEIGHT: Dip = Dip(56.0);
/// The smallest thing that can be clicked.
pub const MIN_TARGET: Dip = Dip(32.0);
pub const TARGET: Dip = Dip(40.0);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Contrast;

    #[test]
    fn texts_are_readable_where_they_are_allowed() {
        for surface in [BODY, ROW, CONTROL] {
            for text in [TEXT, TEXT_SECONDARY, TEXT_FAINT, DANGER, OK, WARN] {
                assert!(
                    text.contrast(surface) >= Contrast::READABLE,
                    "{text:?} on {surface:?}"
                );
            }
        }
        for text in [TEXT, TEXT_SECONDARY, TEXT_FAINT] {
            assert!(text.contrast(PRESSED) >= Contrast::READABLE, "{text:?}");
        }
        assert!(EDGE.contrast(CONTROL) >= Contrast::VISIBLE);
    }
}
