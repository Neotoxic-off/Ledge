//! Diagonal lines, whose density shows a state without colour.

use ledge_win::canvas::{Canvas, Color, Rect};

const PITCH: f32 = 4.0;
const WIDTH: f32 = 1.5;

pub fn hatch(canvas: &Canvas, area: Rect, color: Color) {
    canvas.clipped(area, |canvas| {
        // Each line leans by the height of the area, so the first ones start before its left side.
        let mut left = area.x - area.height;
        while left < area.right() {
            canvas.line(
                (left, area.bottom()),
                (left + area.height, area.y),
                WIDTH,
                color,
            );
            left += PITCH;
        }
    });
}
