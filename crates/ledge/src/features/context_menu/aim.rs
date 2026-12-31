//! Tells whether the pointer is on its way to an open submenu.

use ledge_win::surface::Bounds;

/// A place on the screen, in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pixel {
    pub x: i32,
    pub y: i32,
}

/// True when the pointer moved into the triangle made by its last place and the near side of the
/// submenu: it crosses other rows without choosing them.
pub fn is_heading_to(submenu: Bounds, from: Pixel, to: Pixel) -> bool {
    let left = submenu.x;
    let right = submenu.x.saturating_add_unsigned(submenu.width);
    let near = if from.x < left { left } else { right };
    let top = Pixel {
        x: near,
        y: submenu.y,
    };
    let bottom = Pixel {
        x: near,
        y: submenu.y.saturating_add_unsigned(submenu.height),
    };
    let sides = [
        side(from, top, to),
        side(top, bottom, to),
        side(bottom, from, to),
    ];
    from != to && (sides.iter().all(|&side| side >= 0) || sides.iter().all(|&side| side <= 0))
}

/// On which side of the line `start` to `end` a point is: the sign of the cross product.
fn side(start: Pixel, end: Pixel, point: Pixel) -> i64 {
    let along = |from: i32, to: i32| i64::from(to) - i64::from(from);
    along(start.x, end.x) * along(start.y, point.y)
        - along(start.y, end.y) * along(start.x, point.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: Bounds = Bounds {
        x: 300,
        y: 100,
        width: 260,
        height: 400,
    };
    const FROM: Pixel = Pixel { x: 200, y: 110 };

    #[test]
    fn only_a_move_towards_the_submenu_is_protected() {
        let cases = [
            ((220, 130), true),
            ((260, 300), true),
            ((200, 150), false),
            ((180, 120), false),
            ((220, 60), false),
            ((200, 110), false),
        ];
        for ((x, y), expected) in cases {
            assert_eq!(
                is_heading_to(RIGHT, FROM, Pixel { x, y }),
                expected,
                "{x} {y}"
            );
        }
    }

    #[test]
    fn a_submenu_on_the_left_is_protected_too() {
        let left = Bounds { x: -200, ..RIGHT };
        assert!(is_heading_to(left, FROM, Pixel { x: 150, y: 150 }));
        assert!(!is_heading_to(left, FROM, Pixel { x: 250, y: 150 }));
    }
}
