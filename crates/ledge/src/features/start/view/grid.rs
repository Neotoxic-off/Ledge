//! Where each app goes in the grid, from its top left corner.

use ledge_win::canvas::Rect;

pub const COLUMNS: usize = 7;
/// Width and height.
const CELL: (f32, f32) = (100.0, 92.0);
/// The line that names a group.
pub const HEADER: f32 = 28.0;

#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// How many apps come first, in a group of their own.
    pub pinned: usize,
    pub count: usize,
    pub has_headers: bool,
}

impl Layout {
    /// The name of each group, and how far down it is.
    pub fn headers(self) -> Vec<(&'static str, f32)> {
        if !self.has_headers {
            return Vec::new();
        }
        let used = ("Often used", self.top_of_others() - HEADER);
        let mut headers = Vec::new();
        if self.pinned > 0 {
            headers.push(("Pinned", 0.0));
        }
        if self.count > self.pinned {
            headers.push(used);
        }
        headers
    }

    pub fn cell(self, index: usize) -> Rect {
        let (first, place) = match index.checked_sub(self.pinned) {
            Some(place) => (self.top_of_others(), place),
            None => (self.header(), index),
        };
        let left = repeated(place % COLUMNS, CELL.0);
        let top = first + repeated(place / COLUMNS, CELL.1);
        Rect::new(left, top, CELL.0, CELL.1)
    }

    pub fn height(self) -> f32 {
        let others = self.count.saturating_sub(self.pinned);
        if others == 0 && self.pinned > 0 {
            return self.header() + rows_height(self.pinned);
        }
        self.top_of_others() + rows_height(others)
    }

    const fn header(self) -> f32 {
        if self.has_headers { HEADER } else { 0.0 }
    }

    fn top_of_others(self) -> f32 {
        if self.pinned == 0 {
            return self.header();
        }
        2.0f32.mul_add(self.header(), rows_height(self.pinned))
    }
}

/// A cell in a list that starts at the corner of `list`.
pub fn moved(cell: Rect, list: Rect) -> Rect {
    Rect::new(list.x + cell.x, list.y + cell.y, cell.width, cell.height)
}

/// Whether some of the cell can be seen in the area of the list.
pub fn is_visible(cell: Rect, area: Rect) -> bool {
    cell.bottom() > area.y && cell.y < area.bottom()
}

fn rows_height(count: usize) -> f32 {
    repeated(count.div_ceil(COLUMNS), CELL.1)
}

fn repeated(count: usize, length: f32) -> f32 {
    std::iter::repeat_n(length, count).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_apps_start_on_a_line_of_their_own() {
        let layout = Layout {
            pinned: 8,
            count: 10,
            has_headers: true,
        };
        assert_eq!(layout.headers(), [("Pinned", 0.0), ("Often used", 212.0)]);
        let corner = |index| (layout.cell(index).x, layout.cell(index).y);
        assert_eq!(corner(0), (0.0, 28.0));
        assert_eq!(corner(7), (0.0, 120.0));
        assert_eq!(corner(9), (100.0, 240.0));
        assert_eq!(layout.height(), 332.0);
    }

    #[test]
    fn results_have_no_header() {
        let layout = Layout {
            pinned: 0,
            count: 3,
            has_headers: false,
        };
        assert_eq!(layout.headers(), []);
        assert_eq!((layout.cell(2).x, layout.cell(2).y), (200.0, 0.0));
        assert_eq!(layout.height(), 92.0);
    }

    #[test]
    fn a_cell_that_scrolled_away_is_not_drawn() {
        let area = Rect::new(0.0, 100.0, 700.0, 300.0);
        assert!(is_visible(Rect::new(0.0, 50.0, 100.0, 92.0), area));
        assert!(!is_visible(Rect::new(0.0, 0.0, 100.0, 92.0), area));
        assert!(!is_visible(Rect::new(0.0, 400.0, 100.0, 92.0), area));
    }
}
