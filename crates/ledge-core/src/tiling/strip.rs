//! Columns on a strip longer than the screen, which shows the one that has the focus.

use super::{
    Layout, Room, Splits,
    plan::Axis,
    pull::{Pull, pulled_edge},
    segment::Segment,
};
use crate::geometry::{Rect, to_pixels};

/// The widths are in thousandths of the screen, so that they hold on another one.
const WHOLE: i64 = 1000;
const HALF: i64 = WHOLE / 2;

/// The widths that the user changed, and the first column on the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Strip {
    widths: Vec<i64>,
    first: usize,
}

/// How much of a column the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sight {
    Whole,
    /// Its place goes past the side of the screen: it lies there, partly behind the others.
    Part,
    /// It waits behind the column at the side of the screen, at the same place.
    Nothing,
}

impl Strip {
    pub(super) fn remove(&mut self, column: usize) {
        if column < self.widths.len() {
            self.widths.remove(column);
        }
        if column < self.first {
            self.first -= 1;
        }
    }

    pub(super) fn insert(&mut self, column: usize) {
        if column < self.widths.len() {
            self.widths.insert(column, HALF);
        }
    }

    fn width(&self, column: usize) -> i64 {
        self.widths.get(column).copied().unwrap_or(HALF)
    }

    fn set_width(&mut self, column: usize, width: i64) {
        if self.widths.len() <= column {
            self.widths.resize(column + 1, HALF);
        }
        self.widths[column] = width.clamp(1, WHOLE);
    }
}

impl Room {
    pub(super) fn strip(&self, splits: &Splits) -> Vec<Rect> {
        let columns = self.columns(splits).into_iter();
        columns.map(|(place, _)| place).collect()
    }

    /// The windows that others must cover, from the front to the back.
    #[must_use]
    pub fn waiting(&self, splits: &Splits) -> Vec<usize> {
        if self.layout != Layout::Scroller {
            return Vec::new();
        }
        let columns = self.columns(splits);
        let seen = |wanted: Sight| {
            let numbered = columns.iter().enumerate();
            numbered
                .filter(move |(_, (_, sight))| *sight == wanted)
                .map(|(column, _)| column)
        };
        seen(Sight::Part).chain(seen(Sight::Nothing)).collect()
    }

    /// Slides the strip as little as possible to show a window whole. The other layouts always show it.
    pub fn look_at(&self, splits: &mut Splits, window: usize) {
        if self.layout != Layout::Scroller || window >= self.count {
            return;
        }
        let widths = self.widths(splits);
        let (room, gap) = (i64::from(self.inside().width), self.between());
        let has_room = |columns: &[i32]| {
            let lengths = columns.iter().map(|width| i64::from(*width) + gap);
            lengths.sum::<i64>() - gap <= room
        };
        let mut first = splits.strip.first.min(window);
        while first < window && !has_room(&widths[first..=window]) {
            first += 1;
        }
        // No empty room at the end of the strip while columns wait at its start.
        while first > 0 && has_room(&widths[first - 1..]) {
            first -= 1;
        }
        splits.strip.first = first;
    }

    pub(super) fn pull_strip(
        &self,
        splits: &Splits,
        pull: &Pull,
        least: &[(i32, i32)],
    ) -> Option<Splits> {
        let across = |rect: Rect| Axis::Across.of(rect);
        pulled_edge(across(pull.before), across(pull.now))?;
        let width = *self.widths(splits).get(pull.window)?;
        let least = least.get(pull.window).map_or(1, |size| size.0);
        let wanted = width
            .saturating_add(pull.now.width.saturating_sub(pull.before.width))
            .max(least);
        let mut pulled = splits.clone();
        pulled.strip.set_width(pull.window, self.share_of(wanted));
        Some(pulled)
    }

    pub(super) fn fit_strip(&self, splits: &Splits, least: &[(i32, i32)]) -> Splits {
        let mut fitted = splits.clone();
        let widths = self.widths(splits).into_iter().zip(least).enumerate();
        for (column, (width, (needed, _))) in widths {
            if width < *needed {
                fitted.strip.set_width(column, self.share_of(*needed));
            }
        }
        fitted
    }

    fn between(&self) -> i64 {
        i64::from(self.gaps.inner.0.max(0))
    }

    /// Two halves fill the screen with the gap between them.
    fn widths(&self, splits: &Splits) -> Vec<i32> {
        let whole = i64::from(self.inside().width);
        if self.count == 1 {
            return vec![to_pixels(whole)];
        }
        let gap = self.between();
        let width = |column| {
            let length = (whole + gap) * splits.strip.width(column) / WHOLE - gap;
            to_pixels(length.max(1).min(whole))
        };
        (0..self.count).map(width).collect()
    }

    /// The share that gives at least this width.
    fn share_of(&self, width: i32) -> i64 {
        let gap = self.between();
        let whole = (i64::from(self.inside().width) + gap).max(1);
        ((i64::from(width) + gap) * WHOLE + whole - 1) / whole
    }

    /// The columns before the first one shown wait behind it, those after the last one behind that one.
    fn columns(&self, splits: &Splits) -> Vec<(Rect, Sight)> {
        let area = self.inside();
        let right = i64::from(area.right());
        let column = |start: i64, length: i32| {
            let start = to_pixels(start);
            Axis::Across.rect(Segment { start, length }, Segment::vertical(area))
        };
        let widths = self.widths(splits);
        let first = splits.strip.first.min(self.count.saturating_sub(1));
        let mut start = i64::from(area.x);
        let mut last = column(start, widths.get(first).copied().unwrap_or(0));
        let mut columns = vec![(last, Sight::Nothing); first];
        for width in widths.into_iter().skip(first) {
            let end = start + i64::from(width);
            let sight = if end <= right {
                last = column(start, width);
                Sight::Whole
            } else if start < right {
                last = column(right - i64::from(width), width);
                Sight::Part
            } else {
                Sight::Nothing
            };
            columns.push((last, sight));
            start = end + self.between();
        }
        columns
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::{Direction, Gap, Gaps};

    const fn room(count: usize) -> Room {
        Room {
            layout: Layout::Scroller,
            count,
            mains: 1,
            area: Rect::new(0, 0, 1000, 500),
            gaps: Gaps::even(Gap(10)),
        }
    }

    fn starts(room: Room, splits: &Splits) -> Vec<i32> {
        room.windows(splits).iter().map(|window| window.x).collect()
    }

    #[test]
    fn the_strip_slides_as_little_as_possible() {
        let room = room(4);
        let mut splits = Splits::default();
        assert_eq!(starts(room, &splits), [10, 505, 505, 505]);
        room.look_at(&mut splits, 2);
        assert_eq!(starts(room, &splits), [10, 10, 505, 505]);
        assert_eq!(room.waiting(&splits), [0, 3]);
        room.look_at(&mut splits, 1);
        assert_eq!(starts(room, &splits), [10, 10, 505, 505]);
        room.look_at(&mut splits, 0);
        assert_eq!(room.waiting(&splits), [2, 3]);
    }

    #[test]
    fn a_wider_column_pushes_the_next_one_out_of_sight() {
        let room = room(2);
        let wide = room.nudge(&Splits::default(), 0, (Direction::Right, 200), &[]);
        let splits = wide.unwrap_or_default();
        let expected = [Rect::new(10, 10, 685, 480), Rect::new(505, 10, 485, 480)];
        assert_eq!(room.windows(&splits), expected);
        assert_eq!(room.waiting(&splits), [1]);
        assert_eq!(room.nudge(&splits, 0, (Direction::Up, 50), &[]), None);
        let narrow = room.nudge(&splits, 0, (Direction::Left, 900), &[(300, 100); 2]);
        let width = narrow.map(|narrow| room.windows(&narrow)[0].width);
        assert_eq!(width, Some(300));
    }

    #[test]
    fn the_end_of_the_strip_leaves_no_empty_room() {
        let mut splits = Splits::default();
        room(4).look_at(&mut splits, 3);
        assert_eq!(starts(room(4), &splits), [10, 10, 10, 505]);
        room(4).close(&mut splits, 3);
        room(3).look_at(&mut splits, 2);
        assert_eq!(starts(room(3), &splits), [10, 10, 505]);
        assert_eq!(room(3).open(&mut splits, 1, Direction::Left), 1);
    }

    #[test]
    fn a_column_is_never_narrower_than_its_program() {
        let least = [(100, 100), (700, 100)];
        let fitted = room(2).fit(&Splits::default(), &least);
        assert!(room(2).windows(&fitted)[1].width >= 700);
    }
}
