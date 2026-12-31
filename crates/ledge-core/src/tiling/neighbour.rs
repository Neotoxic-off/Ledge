//! Which window the arrow keys reach.

use super::{Room, Splits, plan::Axis, segment::Segment};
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
        let axis = self.axis();
        (axis.of(rect), axis.other().of(rect))
    }

    pub(super) const fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Across,
            Self::Up | Self::Down => Axis::Down,
        }
    }

    pub(super) const fn sign(self) -> i32 {
        match self {
            Self::Right | Self::Down => 1,
            Self::Left | Self::Up => -1,
        }
    }
}

/// The half of a zone on this side.
#[must_use]
pub fn half(zone: Rect, side: Direction) -> Rect {
    let axis = side.axis();
    let whole = axis.of(zone);
    let length = whole.length / 2;
    let start = if side.sign() < 0 {
        whole.start
    } else {
        whole.end() - length
    };
    axis.rect(Segment { start, length }, axis.other().of(zone))
}

/// A window of this size in the middle of its zone, or as large as the zone allows.
#[must_use]
pub fn centred(zone: Rect, (width, height): (i32, i32)) -> Rect {
    let (width, height) = (width.min(zone.width), height.min(zone.height));
    Rect::new(
        zone.x + (zone.width - width) / 2,
        zone.y + (zone.height - height) / 2,
        width,
        height,
    )
}

impl Room {
    /// The window to reach from `from`. Where windows cover each other, left and right follow their order.
    #[must_use]
    pub fn neighbour(&self, splits: &Splits, from: usize, direction: Direction) -> Option<usize> {
        if self.layout.keeps_apart() {
            return neighbour(&self.windows(splits), from, direction);
        }
        let beside = match direction {
            Direction::Left => from.checked_sub(1),
            Direction::Right => Some(from + 1),
            Direction::Up | Direction::Down => None,
        };
        beside.filter(|window| *window < self.count)
    }
}

/// The window to reach from `from`: one in line with it if possible, then the nearest.
pub(super) fn neighbour(windows: &[Rect], from: usize, direction: Direction) -> Option<usize> {
    let (along, across) = direction.axes(*windows.get(from)?);
    windows
        .iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let (other_along, other_across) = direction.axes(*rect);
            let ahead =
                i64::from(direction.sign()) * (other_along.double_centre() - along.double_centre());
            let aside = (other_across.double_centre() - across.double_centre()).abs();
            let is_out_of_line = !across.overlaps(other_across);
            (ahead > 0).then_some((is_out_of_line, ahead, aside, index))
        })
        .min()
        .map(|(.., index)| index)
}
