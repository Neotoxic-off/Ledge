//! How each style draws a control. Seven constructions, not seven colours.

mod hatching;
mod row;
mod slider;
mod toggle;

pub use row::{button_radius, draw_button, draw_row};
pub use slider::{ValueLabel, draw_signed_slider, draw_slider, slider_shape};
pub use toggle::{draw_switch, draw_toggle};

use ledge_win::canvas::Rect;

const PADDING: f32 = 12.0;

/// The part of a row where its texts go.
fn text_area(row: Rect) -> Rect {
    Rect::new(
        row.x + PADDING,
        row.y,
        (row.width - 2.0 * PADDING).max(0.0),
        row.height,
    )
}

/// A strip at the bottom of an area.
fn floor(area: Rect, height: f32) -> Rect {
    Rect::new(area.x, area.bottom() - height, area.width, height)
}

/// The left part of an area, for a value from 0 to 1.
fn part(area: Rect, value: f32) -> Rect {
    Rect::new(area.x, area.y, area.width * value, area.height)
}
