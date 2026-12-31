//! Switches: a label, its state in words, and a sign that is not only a colour.

use ledge_core::style::Style;
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Rect},
};

use super::{
    super::TextRole, super::Theme, super::draw_icon, draw_row, floor, hatching::hatch, text_area,
};

const STATE_WIDTH: f32 = 40.0;
const TRACK: (f32, f32) = (40.0, 24.0);
/// The shadow of the knob on its track.
const KNOB_SHADOW: f32 = 0.22;
const KNOB_INSET: f32 = 2.0;
const BOX: f32 = 18.0;
const NOTCH: f32 = 10.0;
const BAND: f32 = 6.0;
const FLOOR: f32 = 4.0;
const STRIP: f32 = 24.0;
const CHECK: char = '\u{E73E}';

pub fn draw_toggle(
    canvas: &Canvas,
    theme: Theme,
    area: Rect,
    (name, is_on, part): (&str, bool, f32),
) -> Result<()> {
    let is_pressed_key = theme.style == Style::Keybed && is_on;
    draw_row(canvas, theme, area, is_pressed_key);
    let sign_width = draw_sign(canvas, theme, area, is_on)?;
    let texts = text_area(area);
    let label = Rect::new(
        texts.x + sign_width,
        texts.y,
        (texts.width - sign_width - STATE_WIDTH).max(0.0),
        texts.height,
    );
    canvas.text(name, label, &TextRole::Label.style(theme.text, Align::Left))?;
    if theme.style == Style::Glass {
        draw_switch(canvas, theme, texts, part);
        return Ok(());
    }
    let (word, color) = if is_on {
        ("On", theme.text)
    } else {
        ("Off", theme.muted)
    };
    canvas.text(word, texts, &TextRole::Caption.style(color, Align::Right))
}

/// A track with a knob, on the right. `part` goes from 0, off, to 1, on: the side of the knob tells the state without the colour.
pub fn draw_switch(canvas: &Canvas, theme: Theme, area: Rect, part: f32) {
    let track = Rect::new(
        area.right() - TRACK.0,
        area.y + (area.height - TRACK.1) / 2.0,
        TRACK.0,
        TRACK.1,
    );
    let color = theme.track.towards(theme.accent, part);
    let shift = (TRACK.0 - TRACK.1) * part;
    canvas.fill(track, TRACK.1 / 2.0, color);
    let knob = Rect::new(track.x + shift, track.y, TRACK.1, TRACK.1).inset(KNOB_INSET);
    let shadow = Rect::new(knob.x, knob.y + 1.0, knob.width, knob.height);
    canvas.fill(
        shadow,
        knob.height / 2.0,
        Color::BLACK.with_alpha(KNOB_SHADOW),
    );
    canvas.fill(knob, knob.height / 2.0, Color::WHITE);
}

/// Draws the sign of the style and returns the width it takes on the left.
fn draw_sign(canvas: &Canvas, theme: Theme, area: Rect, is_on: bool) -> Result<f32> {
    match theme.style {
        Style::Ledger | Style::Beacon => return draw_box(canvas, theme, area, is_on),
        Style::Strata if is_on => canvas.fill(floor(area, FLOOR), 0.0, theme.accent),
        Style::Vernier if is_on => {
            let notch = Rect::new(area.right() - NOTCH, area.y, NOTCH, NOTCH);
            canvas.fill(notch, 0.0, theme.accent);
        }
        Style::Enamel if is_on => {
            let band = Rect::new(
                area.x + FLOOR,
                area.y + FLOOR,
                BAND,
                area.height - 2.0 * FLOOR,
            );
            canvas.fill(band, BAND / 2.0, theme.accent);
        }
        Style::Hatch if is_on => {
            let strip = Rect::new(area.x, area.y, STRIP, area.height);
            hatch(canvas, strip, theme.accent);
            return Ok(STRIP);
        }
        _ => {}
    }
    Ok(0.0)
}

/// A box, filled and checked when on.
fn draw_box(canvas: &Canvas, theme: Theme, area: Rect, is_on: bool) -> Result<f32> {
    let place = Rect::new(
        text_area(area).x,
        area.y + (area.height - BOX) / 2.0,
        BOX,
        BOX,
    );
    if is_on {
        canvas.fill(place, theme.control_radius, theme.accent);
        draw_icon(canvas, CHECK, place, theme.on_accent)?;
    } else {
        canvas.stroke(place, theme.control_radius, 1.5, theme.edge);
    }
    Ok(BOX + NOTCH)
}
