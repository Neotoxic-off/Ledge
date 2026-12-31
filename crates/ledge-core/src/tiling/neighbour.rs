//! Which window the arrow keys reach.

use super::segment::Segment;
use crate::geometry::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    /// The dimension of a window along the direction, then the one across it.
    const fn axes(self, rect: Rect) -> (Segment, Segment) {
        let (horizontal, vertical) = (Segment::horizontal(rect), Segment::vertical(rect));
        match self {
            Self::Left | Self::Right => (horizontal, vertical),
            Self::Up | Self::Down => (vertical, horizontal),
        }
    }

    const fn sign(self) -> i64 {
        match self {
            Self::Right | Self::Down => 1,
            Self::Left | Self::Up => -1,
        }
    }
}

/// The window to reach from `from`: one in line with it if possible, then the nearest.
#[must_use]
pub fn neighbour(windows: &[Rect], from: usize, direction: Direction) -> Option<usize> {
    let (along, across) = direction.axes(*windows.get(from)?);
    windows
        .iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let (other_along, other_across) = direction.axes(*rect);
            let ahead = direction.sign() * (other_along.double_centre() - along.double_centre());
            let aside = (other_across.double_centre() - across.double_centre()).abs();
            let is_out_of_line = !across.overlaps(other_across);
            (ahead > 0).then_some((is_out_of_line, ahead, aside, index))
        })
        .min()
        .map(|(.., index)| index)
}
