//! Positions in a view, in device-independent pixels.

use ledge_win::canvas::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    /// Converts a position given in real pixels.
    pub fn from_pixels(x: i32, y: i32, scale: f32) -> Self {
        Self {
            x: to_dip(x, scale),
            y: to_dip(y, scale),
        }
    }

    pub fn is_in(self, area: Rect) -> bool {
        area.contains(self.x, self.y)
    }

    /// The same position seen from another origin.
    pub fn relative_to(self, origin: Self) -> Self {
        Self {
            x: self.x - origin.x,
            y: self.y - origin.y,
        }
    }
}

/// Positions beyond any screen are clamped.
pub fn to_dip(pixels: i32, scale: f32) -> f32 {
    let limit = i32::from(i16::MAX);
    i16::try_from(pixels.clamp(-limit, limit)).map_or(0.0, |value| f32::from(value) / scale)
}

/// Cuts an area into rows, from top to bottom.
#[derive(Debug, Clone, Copy)]
pub struct Rows {
    area: Rect,
    gap: f32,
    next: f32,
}

impl Rows {
    pub const fn new(area: Rect, gap: f32) -> Self {
        Self {
            area,
            gap,
            next: area.y,
        }
    }

    /// The next row, which may go below the area.
    pub fn row(&mut self, height: f32) -> Rect {
        let row = Rect::new(self.area.x, self.next, self.area.width, height);
        self.next = row.bottom() + self.gap;
        row
    }

    /// What is left below the last row.
    pub fn rest(self) -> Rect {
        let height = (self.area.bottom() - self.next).max(0.0);
        Rect::new(self.area.x, self.next, self.area.width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_from_pixels_undoes_the_scale() {
        let point = Point::from_pixels(150, -30, 1.5);
        assert_eq!(point, Point { x: 100.0, y: -20.0 });
    }

    #[test]
    fn rows_follow_each_other_with_a_gap() {
        let mut rows = Rows::new(Rect::new(10.0, 20.0, 100.0, 100.0), 4.0);
        assert_eq!(rows.row(30.0), Rect::new(10.0, 20.0, 100.0, 30.0));
        assert_eq!(rows.row(30.0), Rect::new(10.0, 54.0, 100.0, 30.0));
        assert_eq!(rows.rest(), Rect::new(10.0, 88.0, 100.0, 32.0));
        rows.row(200.0);
        assert_eq!(rows.rest().height, 0.0);
    }
}
