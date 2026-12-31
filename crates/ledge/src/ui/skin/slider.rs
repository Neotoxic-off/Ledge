//! Sliders: the same value, shown in seven ways.

use ledge_core::style::Style;
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Rect, TextStyle},
};

use super::{
    super::TextRole, super::Theme, super::draw_icon, draw_row, floor, hatching::hatch, part,
    text_area,
};

const FLOOR: f32 = 4.0;
const TICK_GAP: f32 = 8.0;
const TICK_COUNT: u8 = 50;
/// Every fifth tick is taller.
const TALL_TICK: u8 = 5;
const TICK_HEIGHTS: (f32, f32) = (5.0, 9.0);
const INDEX_WIDTH: f32 = 2.0;
const UNDERLINE: f32 = 2.0;
const TUBE: f32 = 10.0;
const HATCHED: f32 = 10.0;
const END_EDGE: f32 = 3.0;
const GROOVE: f32 = 6.0;
const CAP: (f32, f32) = (20.0, 14.0);
const BEACON_FIGURE: f32 = 28.0;
const HAIRLINE: f32 = 1.0;
const CAPSULE_TOP: f32 = 26.0;
/// The least and the greatest height.
const CAPSULE: (f32, f32) = (10.0, 26.0);
/// The room of the words at the right end of a slider that carries them.
const WORDS: f32 = 40.0;
const WORDS_RIGHT: f32 = 16.0;
const EMPTY_ALPHA: f32 = 0.12;

/// What a slider is about, and its value in words.
#[derive(Debug, Clone, Copy)]
pub struct ValueLabel<'a> {
    pub name: &'a str,
    pub value: &'a str,
}

/// `value` goes from 0 to 1.
pub fn draw_slider(
    canvas: &Canvas,
    theme: Theme,
    area: Rect,
    value: f32,
    label: ValueLabel<'_>,
) -> Result<()> {
    if theme.style == Style::Glass {
        return draw_capsule(canvas, theme, area, value, label);
    }
    if theme.style != Style::Vernier && theme.style != Style::Ledger {
        draw_row(canvas, theme, area, false);
    }
    let inner = text_area(area);
    match theme.style {
        // Drawn above, with its own label.
        Style::Glass => {}
        Style::Strata => {
            let track = floor(area, FLOOR);
            canvas.fill(track, 0.0, theme.track);
            canvas.fill(part(track, value), 0.0, theme.accent);
        }
        Style::Vernier => draw_ruler(canvas, theme, area, value),
        Style::Ledger => {
            let line = floor(area, UNDERLINE);
            canvas.fill(line, 0.0, theme.track);
            canvas.fill(part(line, value), 0.0, theme.accent);
        }
        Style::Enamel => draw_tube(canvas, theme, floor(inner, TUBE + 2.0), value),
        Style::Hatch => draw_hatched(canvas, theme, area, value),
        Style::Keybed => draw_fader(canvas, theme, inner, value),
        Style::Beacon => {
            let line = floor(area, FLOOR);
            canvas.stroke(line, 0.0, HAIRLINE, theme.edge);
            canvas.fill(part(line, value), 0.0, theme.text);
        }
    }
    draw_label(canvas, theme, inner, label)
}

fn draw_label(canvas: &Canvas, theme: Theme, area: Rect, label: ValueLabel<'_>) -> Result<()> {
    let value_style = match theme.style {
        Style::Beacon => TextStyle {
            size: BEACON_FIGURE,
            ..TextRole::Strong.style(theme.text, Align::Right)
        },
        Style::Ledger => TextRole::Strong.style(theme.text, Align::Right),
        _ => TextRole::Label.style(theme.muted, Align::Right),
    };
    let width = canvas.measure(label.value, &value_style, area.width)?.width;
    let name = Rect::new(
        area.x,
        area.y,
        (area.width - width - FLOOR).max(0.0),
        area.height,
    );
    let name_style = TextRole::Label.style(theme.text, Align::Left);
    canvas.text(label.name, name, &name_style)?;
    canvas.text(label.value, area, &value_style)
}

/// The part of a slider that answers to the pointer, and its radius.
pub fn slider_shape(theme: Theme, area: Rect) -> (Rect, f32) {
    if theme.style != Style::Glass {
        return (area, theme.control_radius.min(area.height / 2.0));
    }
    let track = capsule(area);
    (track, track.height / 2.0)
}

fn capsule(area: Rect) -> Rect {
    let height = (area.height - CAPSULE_TOP).clamp(CAPSULE.0, CAPSULE.1);
    Rect::new(area.x, area.y + CAPSULE_TOP, area.width, height)
}

/// The name and the value, above a thick capsule that fills with the accent.
fn draw_capsule(
    canvas: &Canvas,
    theme: Theme,
    area: Rect,
    value: f32,
    label: ValueLabel<'_>,
) -> Result<()> {
    let words = Rect::new(area.x, area.y, area.width, CAPSULE_TOP - 2.0);
    let name = TextRole::Label.style(theme.text, Align::Left);
    canvas.text(label.name, words, &name)?;
    let shown = TextRole::Label.style(theme.muted, Align::Right);
    canvas.text(label.value, words, &shown)?;
    let track = capsule(area);
    let (height, radius) = (track.height, track.height / 2.0);
    canvas.fill(track, radius, theme.text.with_alpha(EMPTY_ALPHA));
    // Never narrower than its round ends.
    let reached = height + (area.width - height) * value;
    let level = Rect::new(track.x, track.y, reached, height);
    canvas.fill(level, radius, theme.accent);
    Ok(())
}

/// Fills a track from the left, with a sign on that end and the value in words on the other. Returns the track, for
/// the light of the pointer.
pub fn draw_signed_slider(
    canvas: &Canvas,
    theme: Theme,
    area: Rect,
    (value, glyph, words): (f32, char, &str),
) -> Result<(Rect, f32)> {
    let radius = match theme.style {
        Style::Glass => area.height / 2.0,
        _ => theme.control_radius.min(area.height / 2.0),
    };
    canvas.fill(area, radius, theme.text.with_alpha(EMPTY_ALPHA));
    // Never narrower than the sign on it.
    let reached = (area.width - area.height).mul_add(value, area.height);
    let level = Rect::new(area.x, area.y, reached, area.height);
    canvas.fill(level, radius, theme.accent);
    let sign = Rect::new(area.x, area.y, area.height, area.height);
    draw_icon(canvas, glyph, sign, theme.on_accent)?;
    let is_covered = reached > area.width - WORDS;
    let ink = if is_covered {
        theme.on_accent
    } else {
        theme.muted
    };
    let place = Rect::new(area.x, area.y, area.width - WORDS_RIGHT, area.height);
    canvas.text(words, place, &TextRole::Strong.style(ink, Align::Right))?;
    Ok((area, radius))
}

/// A tape that slides under a fixed index.
fn draw_ruler(canvas: &Canvas, theme: Theme, area: Rect, value: f32) {
    let centre = area.x + area.width / 2.0;
    let start = centre - value * f32::from(TICK_COUNT) * TICK_GAP;
    canvas.clipped(area, |canvas| {
        for tick in 0..=TICK_COUNT {
            let height = if tick % TALL_TICK == 0 {
                TICK_HEIGHTS.1
            } else {
                TICK_HEIGHTS.0
            };
            let x = start + f32::from(tick) * TICK_GAP;
            let line = Rect::new(x, area.bottom() - height, HAIRLINE, height);
            canvas.fill(line, 0.0, theme.edge);
        }
    });
    let index = Rect::new(
        centre - INDEX_WIDTH / 2.0,
        area.bottom() - TICK_HEIGHTS.1 - FLOOR,
        INDEX_WIDTH,
        TICK_HEIGHTS.1 + FLOOR,
    );
    canvas.fill(index, 0.0, theme.accent);
}

/// An outlined tube with a solid bead.
fn draw_tube(canvas: &Canvas, theme: Theme, area: Rect, value: f32) {
    let tube = Rect::new(area.x, area.y, area.width, TUBE);
    canvas.stroke(tube, TUBE / 2.0, 1.5, theme.text);
    let size = TUBE - 2.0 * UNDERLINE;
    let travel = tube.width - size - 2.0 * UNDERLINE;
    let bead = Rect::new(
        tube.x + UNDERLINE + travel * value,
        tube.y + UNDERLINE,
        size,
        size,
    );
    canvas.fill(bead, size / 2.0, theme.accent);
}

fn draw_hatched(canvas: &Canvas, theme: Theme, area: Rect, value: f32) {
    let bar = floor(area, HATCHED);
    let filled = part(bar, value);
    canvas.stroke(bar, 0.0, HAIRLINE, theme.edge);
    hatch(canvas, filled, theme.accent);
    let left = (filled.right() - END_EDGE).max(bar.x);
    canvas.fill(
        Rect::new(left, bar.y, END_EDGE, bar.height),
        0.0,
        theme.accent,
    );
}

/// A groove with a cap marked by a line.
fn draw_fader(canvas: &Canvas, theme: Theme, area: Rect, value: f32) {
    let top = area.bottom() - CAP.1 - UNDERLINE;
    let groove = Rect::new(area.x, top + (CAP.1 - GROOVE) / 2.0, area.width, GROOVE);
    canvas.fill(groove, GROOVE / 2.0, theme.background);
    let cap = Rect::new(area.x + (area.width - CAP.0) * value, top, CAP.0, CAP.1);
    canvas.fill(cap, UNDERLINE, theme.edge);
    let line = Rect::new(
        cap.x + (CAP.0 - UNDERLINE) / 2.0,
        cap.y,
        UNDERLINE,
        cap.height,
    );
    canvas.fill(line, 0.0, theme.accent);
}
