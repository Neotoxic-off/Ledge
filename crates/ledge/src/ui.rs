//! Controls shared by the bar and the panels.

use ledge_win::canvas::{Canvas, Color, Rect};

const HOVER_ALPHA: f32 = 0.08;

/// Colours and shape of the current style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
}

/// Lightens a control while the pointer is over it.
pub fn draw_hover(canvas: &Canvas, theme: Theme, area: Rect, radius: f32) {
    canvas.fill(area, radius, theme.text.with_alpha(HOVER_ALPHA));
}
