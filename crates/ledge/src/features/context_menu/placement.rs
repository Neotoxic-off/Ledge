//! Where a menu goes on the screen, in real pixels.

use ledge_win::{canvas::Rect, surface::Bounds};

/// What a menu opens from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The place of the pointer.
    Point { x: i32, y: i32 },
    /// A row of another menu: its place on the screen.
    Row(Bounds),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Horizontal {
    FromLeft,
    FromRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vertical {
    FromTop,
    FromBottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub bounds: Bounds,
    /// The corner that the menu grows from.
    pub corner: (Horizontal, Vertical),
}

/// Opens to the right and down when there is room, and never leaves `screen`.
pub fn place(anchor: Anchor, size: (u32, u32), screen: Bounds) -> Placement {
    let width = size.0.min(screen.width).cast_signed();
    let height = size.1.min(screen.height).cast_signed();
    let (right_edge, bottom_edge) = (
        screen.x.saturating_add_unsigned(screen.width),
        screen.y.saturating_add_unsigned(screen.height),
    );
    // The place when it opens right or down, then when it opens left or up.
    let (after, before, down, up) = match anchor {
        Anchor::Point { x, y } => (x, x - width, y, y - height),
        Anchor::Row(row) => (
            row.x.saturating_add_unsigned(row.width),
            row.x - width,
            row.y,
            row.y.saturating_add_unsigned(row.height) - height,
        ),
    };
    let (x, horizontal) = if after + width <= right_edge {
        (after, Horizontal::FromLeft)
    } else {
        (before, Horizontal::FromRight)
    };
    let (y, vertical) = if down + height <= bottom_edge {
        (down, Vertical::FromTop)
    } else {
        (up, Vertical::FromBottom)
    };
    Placement {
        bounds: Bounds {
            x: x.min(right_edge - width).max(screen.x),
            y: y.min(bottom_edge - height).max(screen.y),
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
        },
        corner: (horizontal, vertical),
    }
}

/// The visible part of a menu of this size while it opens; `progress` goes from 0 to 1.
pub fn visible_part(
    (width, height): (f32, f32),
    corner: (Horizontal, Vertical),
    progress: f32,
) -> Rect {
    let (shown_width, shown_height) = (width * progress, height * progress);
    let x = match corner.0 {
        Horizontal::FromLeft => 0.0,
        Horizontal::FromRight => width - shown_width,
    };
    let y = match corner.1 {
        Vertical::FromTop => 0.0,
        Vertical::FromBottom => height - shown_height,
    };
    Rect::new(x, y, shown_width, shown_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds {
        x: -1080,
        y: 0,
        width: 1080,
        height: 1920,
    };

    fn at(x: i32, y: i32) -> Placement {
        place(Anchor::Point { x, y }, (300, 400), SCREEN)
    }

    #[test]
    fn a_menu_opens_down_and_right_of_the_pointer() {
        let placement = at(-1000, 100);
        assert_eq!((placement.bounds.x, placement.bounds.y), (-1000, 100));
        assert_eq!(placement.corner, (Horizontal::FromLeft, Vertical::FromTop));
    }

    #[test]
    fn a_menu_near_the_far_corner_opens_the_other_way() {
        let placement = at(-10, 1900);
        assert_eq!((placement.bounds.x, placement.bounds.y), (-310, 1500));
        assert_eq!(
            placement.corner,
            (Horizontal::FromRight, Vertical::FromBottom)
        );
    }

    #[test]
    fn a_menu_taller_than_the_screen_fills_it() {
        let placement = place(Anchor::Point { x: -500, y: 900 }, (300, 5000), SCREEN);
        assert_eq!((placement.bounds.y, placement.bounds.height), (0, 1920));
    }

    #[test]
    fn a_submenu_sits_beside_its_row() {
        let row = Bounds {
            x: -900,
            y: 200,
            width: 300,
            height: 32,
        };
        let right = place(Anchor::Row(row), (300, 400), SCREEN).bounds;
        assert_eq!((right.x, right.y), (-600, 200));
        let edge = Bounds { x: -400, ..row };
        let left = place(Anchor::Row(edge), (300, 400), SCREEN).bounds;
        assert_eq!((left.x, left.y), (-700, 200));
    }

    #[test]
    fn a_menu_grows_from_its_corner() {
        let corner = (Horizontal::FromRight, Vertical::FromTop);
        let part = visible_part((300.0, 400.0), corner, 0.5);
        assert_eq!(part, Rect::new(150.0, 0.0, 150.0, 200.0));
    }
}
