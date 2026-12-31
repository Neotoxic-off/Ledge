//! Where windows that float go. Every place is in real pixels.

use crate::geometry::Rect;
use crate::tiling::Direction;

/// Between two windows of a cascade.
const CASCADE: i32 = 40;

/// A corner of a window, the one that the user pulls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    horizontal: Side,
    vertical: Side,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Left or top.
    Start,
    /// Right or bottom.
    End,
}

/// How far a key moves a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub direction: Direction,
    pub length: i32,
}

/// The middle of `area`. A window that is larger is made as large as it.
#[must_use]
pub fn centred(window: Rect, area: Rect) -> Rect {
    let width = window.width.min(area.width);
    let height = window.height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// The place of one of several windows shown together in the middle: each one is a little lower than the one before.
#[must_use]
pub fn cascaded(window: Rect, area: Rect, position: usize) -> Rect {
    let shift = i32::try_from(position).unwrap_or(0).saturating_mul(CASCADE);
    let first = centred(window, area);
    inside(moved(first, (shift, shift)), area)
}

#[must_use]
pub const fn moved(window: Rect, (x, y): (i32, i32)) -> Rect {
    Rect {
        x: window.x.saturating_add(x),
        y: window.y.saturating_add(y),
        ..window
    }
}

/// A step to one side, without leaving `area`.
#[must_use]
pub fn stepped(window: Rect, step: Step, area: Rect) -> Rect {
    let by = match step.direction {
        Direction::Left => (-step.length, 0),
        Direction::Right => (step.length, 0),
        Direction::Up => (0, -step.length),
        Direction::Down => (0, step.length),
    };
    inside(moved(window, by), area)
}

/// Brings a window back into `area`. One that is larger keeps its top left corner there.
pub(super) fn inside(window: Rect, area: Rect) -> Rect {
    Rect {
        x: window.x.min(area.right() - window.width).max(area.x),
        y: window.y.min(area.bottom() - window.height).max(area.y),
        ..window
    }
}

#[must_use]
pub fn nearest_corner(window: Rect, (x, y): (i32, i32)) -> Corner {
    let side = |is_first: bool| if is_first { Side::Start } else { Side::End };
    Corner {
        horizontal: side(x < window.x + window.width / 2),
        vertical: side(y < window.y + window.height / 2),
    }
}

/// The window once its corner was pulled by `by`. The opposite corner does not move, and no side gets under `least`.
#[must_use]
pub fn resized(window: Rect, corner: Corner, by: (i32, i32), least: (i32, i32)) -> Rect {
    let (x, width) = pulled((window.x, window.width), corner.horizontal, by.0, least.0);
    let (y, height) = pulled((window.y, window.height), corner.vertical, by.1, least.1);
    Rect::new(x, y, width, height)
}

fn pulled((start, length): (i32, i32), side: Side, by: i32, least: i32) -> (i32, i32) {
    match side {
        Side::Start => {
            let kept = length.saturating_sub(by).max(least);
            (start + length - kept, kept)
        }
        Side::End => (start, length.saturating_add(by).max(least)),
    }
}
