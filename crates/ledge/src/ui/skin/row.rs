//! Rows and buttons.

use ledge_core::style::Style;
use ledge_win::canvas::{Canvas, Color, Rect};

use super::{super::Theme, floor, hatching::hatch};

const HAIRLINE: f32 = 1.0;
const SELECTED_ALPHA: f32 = 0.2;
const OUTLINE_ALPHA: f32 = 0.45;
const OUTLINE: f32 = 2.0;
const HATCHED_STRIP: f32 = 12.0;
const KEY_SIDE: f32 = 3.0;
const MARKER: (f32, f32) = (4.0, 16.0);

/// The ground of a row, before its texts.
pub fn draw_row(canvas: &Canvas, theme: Theme, area: Rect, is_selected: bool) {
    match theme.style {
        Style::Glass => draw_sheet(canvas, theme, area, is_selected),
        Style::Strata => draw_shelf(canvas, theme, area, is_selected),
        Style::Vernier | Style::Ledger => {
            if is_selected {
                canvas.fill(area, theme.control_radius, theme.text.with_alpha(0.08));
            }
            canvas.fill(floor(area, HAIRLINE), 0.0, theme.border);
        }
        Style::Enamel => {
            let (width, color) = if is_selected {
                (OUTLINE, theme.text)
            } else {
                (HAIRLINE, theme.edge)
            };
            canvas.fill(area, theme.control_radius, theme.raised);
            canvas.stroke(area, theme.control_radius, width, color);
        }
        Style::Hatch => {
            canvas.stroke(area, theme.control_radius, HAIRLINE, theme.edge);
            if is_selected {
                let strip = Rect::new(area.x, area.y, HATCHED_STRIP, area.height);
                hatch(canvas, strip, theme.text);
            }
        }
        Style::Keybed => draw_key(canvas, theme, area, is_selected),
        Style::Beacon => {
            if is_selected {
                canvas.stroke(area, theme.control_radius, OUTLINE, theme.text);
            }
        }
    }
}

/// The radius of a button, and of the light on it.
pub fn button_radius(theme: Theme, area: Rect) -> f32 {
    match theme.style {
        // Capsules.
        Style::Glass => area.height / 2.0,
        _ => theme.control_radius,
    }
}

/// A button filled with one colour; the caller writes its label.
pub fn draw_button(canvas: &Canvas, theme: Theme, area: Rect, fill: Color) {
    let radius = button_radius(theme, area);
    canvas.fill(area, radius, fill);
    if theme.style == Style::Keybed {
        canvas.fill(floor(area, KEY_SIDE), 0.0, Color::BLACK.with_alpha(0.25));
    }
}

/// A clear sheet; the selected one takes the accent, with its outline.
fn draw_sheet(canvas: &Canvas, theme: Theme, area: Rect, is_selected: bool) {
    let radius = theme.control_radius.min(area.height / 2.0);
    if is_selected {
        canvas.fill(area, radius, theme.accent.with_alpha(SELECTED_ALPHA));
        let outline = theme.accent.with_alpha(OUTLINE_ALPHA);
        canvas.stroke(area, radius, HAIRLINE, outline);
    } else {
        canvas.fill(area, radius, theme.raised);
    }
}

/// A slab; the selected one has an upright marker.
fn draw_shelf(canvas: &Canvas, theme: Theme, area: Rect, is_selected: bool) {
    canvas.fill(area, theme.control_radius, theme.raised);
    if is_selected {
        let marker = Rect::new(
            area.x,
            area.y + (area.height - MARKER.1) / 2.0,
            MARKER.0,
            MARKER.1,
        );
        canvas.fill(marker, 0.0, theme.accent);
    }
}

/// A key with a darker lower side; pressed, it sits lower and its side disappears.
fn draw_key(canvas: &Canvas, theme: Theme, area: Rect, is_pressed: bool) {
    if is_pressed {
        let sunk = Rect::new(area.x, area.y + OUTLINE, area.width, area.height - OUTLINE);
        canvas.fill(sunk, theme.control_radius, theme.raised);
        let line = Rect::new(area.x, sunk.y, area.width, OUTLINE);
        canvas.fill(line, 0.0, theme.accent);
    } else {
        canvas.fill(area, theme.control_radius, theme.raised);
        canvas.fill(floor(area, KEY_SIDE), 0.0, Color::BLACK.with_alpha(0.35));
    }
}
