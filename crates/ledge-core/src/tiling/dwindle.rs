//! The spiral: each window takes half of the room that is left, and the others share the rest.

use std::ops::Range;

use super::{
    Gap, Layout, Room,
    fit::widen,
    plan::{Axis, along},
    pull::{Edge, Pull, follow, pulled_edge},
    segment::Segment,
    splits::Splits,
    tree::{HALVES, Node},
};
use crate::geometry::Rect;

/// With more windows, the last ones would be too small to use: they share a grid.
const MOST_WINDOWS: usize = 7;

/// A cut of the tree on the screen.
struct Cut {
    axis: Axis,
    /// The windows on its two sides.
    windows: Range<usize>,
    /// The first window of its second side.
    middle: usize,
    parts: Vec<Segment>,
}

/// The tree on the screen: a cut comes before those on its sides.
struct Spiral {
    gap: Gap,
    cuts: Vec<Cut>,
    windows: Vec<Rect>,
}

impl Room {
    pub(super) fn is_spiral(&self) -> bool {
        self.layout == Layout::Dwindle && self.count <= MOST_WINDOWS
    }

    pub(super) fn spiral(&self, splits: &Splits) -> Vec<Rect> {
        match self.count {
            0 => Vec::new(),
            _ => self.lay_out(splits).windows,
        }
    }

    fn lay_out(&self, splits: &Splits) -> Spiral {
        let mut tree = splits.tree.clone();
        tree.resize(self.count);
        let mut spiral = Spiral {
            gap: self.gaps.inner,
            cuts: Vec::new(),
            windows: Vec::new(),
        };
        spiral.visit(&tree, self.inside(), self.inside());
        spiral
    }

    /// The cut between a window and what is next to it.
    fn cut_of(&self, splits: &Splits, window: usize) -> Option<Cut> {
        if !self.is_spiral() {
            return None;
        }
        let mut cuts = self.lay_out(splits).cuts.into_iter().rev();
        cuts.find(|cut| cut.windows.contains(&window))
    }

    /// The splits once the one that holds a window turned from side by side to stacked, or back. `None` when the layout
    /// has none of its own.
    #[must_use]
    pub fn turn(&self, splits: &Splits, window: usize) -> Option<Splits> {
        let cut = self.cut_of(splits, window)?;
        let mut turned = splits.clone();
        turned.tree.resize(self.count);
        turned.tree.cut(&cut.windows)?.axis = Some(cut.axis.other());
        Some(turned)
    }

    /// Exchanges the two sides of the split that holds a window: their sizes, and their windows in `order`.
    #[must_use]
    pub fn exchange<T>(&self, splits: &Splits, order: &mut [T], window: usize) -> Option<Splits> {
        let cut = self.cut_of(splits, window)?;
        let windows = order.get_mut(cut.windows.clone())?;
        let mut exchanged = splits.clone();
        exchanged.tree.resize(self.count);
        let node = exchanged.tree.cut(&cut.windows)?;
        node.sides.swap(0, 1);
        node.shares.reverse();
        windows.rotate_left(cut.middle - cut.windows.start);
        Some(exchanged)
    }

    /// From the largest cut to the smallest: each one leaves enough room for all those after it.
    pub(super) fn fit_spiral(&self, splits: &Splits, least: &[(i32, i32)]) -> Splits {
        let mut fitted = splits.clone();
        fitted.tree.resize(self.count);
        for level in 0..self.count.saturating_sub(1) {
            let spiral = self.lay_out(&fitted);
            let Some(cut) = spiral.cuts.get(level) else {
                break;
            };
            if let Some(lengths) = widen(&cut.parts, &spiral.least_of_sides(cut, least)) {
                fitted.tree.share(&cut.windows, &lengths);
            }
        }
        fitted
    }

    /// The nearest cut with the window on the side of the border that the user pulls.
    pub(super) fn pull_spiral(
        &self,
        splits: &Splits,
        pull: &Pull,
        least: &[(i32, i32)],
    ) -> Option<Splits> {
        let spiral = self.lay_out(splits);
        let mut pulled = None;
        for axis in [Axis::Across, Axis::Down] {
            let Some(edge) = pulled_edge(axis.of(pull.before), axis.of(pull.now)) else {
                continue;
            };
            let part = match edge {
                Edge::End(_) => 0,
                Edge::Start(_) => 1,
            };
            let holds = |cut: &&Cut| cut.axis == axis && cut.side(part).contains(&pull.window);
            let Some(cut) = spiral.cuts.iter().rev().find(holds) else {
                continue;
            };
            let sizes = spiral.least_of_sides(cut, least);
            if let Some(lengths) = follow(&cut.parts, part, edge, &sizes) {
                let changed = pulled.get_or_insert_with(|| splits.clone());
                changed.tree.resize(self.count);
                changed.tree.share(&cut.windows, &lengths);
            }
        }
        pulled
    }
}

impl Cut {
    fn side(&self, part: usize) -> Range<usize> {
        match part {
            0 => self.windows.start..self.middle,
            _ => self.middle..self.windows.end,
        }
    }
}

impl Spiral {
    /// `equal` is the room if no border had been pulled: a pulled one must not turn the cuts after it.
    fn visit(&mut self, node: &Node, room: Rect, equal: Rect) {
        let Node::Cut(cut) = node else {
            self.windows.push(room);
            return;
        };
        let axis = cut.axis.unwrap_or_else(|| Axis::long_side(equal));
        let parts = axis.of(room).share(&cut.shares, self.gap);
        let halves = axis.of(equal).share(&HALVES, self.gap);
        let first = self.windows.len();
        self.cuts.push(Cut {
            axis,
            windows: first..first + node.count(),
            middle: first + cut.sides[0].count(),
            parts: parts.clone(),
        });
        for (side, (part, half)) in cut.sides.iter().zip(parts.into_iter().zip(halves)) {
            let place = axis.rect(part, axis.other().of(room));
            self.visit(side, place, axis.rect(half, axis.other().of(equal)));
        }
    }

    fn least_of_sides(&self, cut: &Cut, least: &[(i32, i32)]) -> [i32; 2] {
        [0, 1].map(|part| self.least_of(&cut.side(part), cut.axis, least))
    }

    /// The least length of windows that share a side, with the gaps between them.
    fn least_of(&self, windows: &Range<usize>, axis: Axis, least: &[(i32, i32)]) -> i32 {
        let Some(cut) = self.cuts.iter().find(|cut| cut.windows == *windows) else {
            let size = least.get(windows.start);
            return size.map_or(0, |size| along(axis, *size));
        };
        let [first, second] = [0, 1].map(|part| self.least_of(&cut.side(part), axis, least));
        if cut.axis == axis {
            first.saturating_add(self.gap.0).saturating_add(second)
        } else {
            first.max(second)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::{Direction, Gaps};

    const AREA: Rect = Rect::new(0, 0, 1000, 600);

    const fn room(count: usize, gap: i32) -> Room {
        Room {
            layout: Layout::Dwindle,
            count,
            mains: 1,
            area: AREA,
            gaps: Gaps::even(Gap(gap)),
        }
    }

    #[test]
    fn each_window_takes_half_of_what_is_left() {
        let windows = room(4, 0).windows(&Splits::default());
        let expected = [
            Rect::new(0, 0, 500, 600),
            Rect::new(500, 0, 500, 300),
            Rect::new(500, 300, 250, 300),
            Rect::new(750, 300, 250, 300),
        ];
        assert_eq!(windows, expected);
        assert_eq!(room(0, 0).windows(&Splits::default()), []);
    }

    #[test]
    fn the_same_gap_is_everywhere() {
        let windows = room(3, 10).windows(&Splits::default());
        let expected = [
            Rect::new(10, 10, 485, 580),
            Rect::new(505, 10, 485, 285),
            Rect::new(505, 305, 485, 285),
        ];
        assert_eq!(windows, expected);
        let alone = room(1, 10).windows(&Splits::default());
        assert_eq!(alone, [Rect::new(10, 10, 980, 580)]);
    }

    #[test]
    fn the_gap_around_the_windows_is_another_one() {
        let mut room = room(2, 10);
        room.gaps.outer = Gap(40);
        let expected = [Rect::new(40, 40, 455, 520), Rect::new(505, 40, 455, 520)];
        assert_eq!(room.windows(&Splits::default()), expected);
    }

    #[test]
    fn a_pulled_border_moves_the_windows_on_both_sides() {
        let room = room(3, 0);
        let before = Rect::new(500, 300, 500, 300);
        let pull = Pull {
            window: 2,
            before,
            now: Rect::new(400, 200, 600, 400),
        };
        let splits = room.pull(&Splits::default(), &pull, &[]);
        let expected = [
            Rect::new(0, 0, 400, 600),
            Rect::new(400, 0, 600, 200),
            Rect::new(400, 200, 600, 400),
        ];
        assert_eq!(
            splits.map(|splits| room.windows(&splits)),
            Some(expected.to_vec())
        );
    }

    #[test]
    fn the_side_of_the_screen_is_not_a_border() {
        let pull = Pull {
            window: 1,
            before: Rect::new(500, 0, 500, 600),
            now: Rect::new(500, 0, 400, 600),
        };
        assert_eq!(room(2, 0).pull(&Splits::default(), &pull, &[]), None);
    }

    #[test]
    fn a_window_that_leaves_takes_its_border_with_it() {
        let mut splits = Splits::default();
        splits.tree.resize(3);
        splits.tree.share(&(0..3), &[700, 300]);
        splits.tree.share(&(1..3), &[200, 400]);
        room(3, 0).close(&mut splits, 0);
        let windows = room(2, 0).windows(&splits);
        assert_eq!(windows.first().map(|first| first.width), Some(333));
    }

    #[test]
    fn the_keyboard_moves_the_border_next_to_a_window() {
        let room = room(2, 0);
        let widths = |window, direction| {
            let splits = room.nudge(
                &Splits::default(),
                window,
                (direction, 100),
                &[(200, 120); 2],
            );
            splits.map(|splits| room.windows(&splits)[0].width)
        };
        assert_eq!(widths(0, Direction::Right), Some(600));
        assert_eq!(widths(0, Direction::Left), Some(400));
        assert_eq!(widths(1, Direction::Right), Some(600));
        assert_eq!(widths(1, Direction::Left), Some(400));
        assert_eq!(widths(1, Direction::Up), None);
    }

    #[test]
    fn a_split_turns_and_turns_back() {
        let room = room(3, 0);
        let turned = room.turn(&Splits::default(), 2).unwrap_or_default();
        let expected = [
            Rect::new(0, 0, 500, 600),
            Rect::new(500, 0, 250, 600),
            Rect::new(750, 0, 250, 600),
        ];
        assert_eq!(room.windows(&turned), expected);
        let back = room.turn(&turned, 1).unwrap_or_default();
        assert_eq!(room.windows(&back), room.windows(&Splits::default()));
        assert_eq!(self::room(1, 0).turn(&back, 0), None);
    }

    #[test]
    fn the_sides_of_a_split_change_places_with_their_sizes() {
        let room = room(3, 0);
        let mut splits = Splits::default();
        splits.tree.resize(3);
        splits.tree.share(&(0..3), &[700, 300]);
        let mut order = ['a', 'b', 'c'];
        let exchanged = room.exchange(&splits, &mut order, 0).unwrap_or_default();
        assert_eq!(order, ['b', 'c', 'a']);
        let expected = [
            Rect::new(0, 0, 300, 300),
            Rect::new(0, 300, 300, 300),
            Rect::new(300, 0, 700, 600),
        ];
        assert_eq!(room.windows(&exchanged), expected);
    }

    #[test]
    fn a_window_opens_on_the_chosen_side() {
        let mut splits = Splits::default();
        assert_eq!(room(2, 0).open(&mut splits, 0, Direction::Up), 0);
        let expected = [
            Rect::new(0, 0, 500, 300),
            Rect::new(0, 300, 500, 300),
            Rect::new(500, 0, 500, 600),
        ];
        assert_eq!(room(3, 0).windows(&splits), expected);
        assert_eq!(room(3, 0).open(&mut splits, 2, Direction::Right), 3);
        let windows = room(4, 0).windows(&splits);
        assert_eq!(windows[3], Rect::new(750, 0, 250, 600));
    }
}
