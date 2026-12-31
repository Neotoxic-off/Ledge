//! The spiral: each window takes half of the room that is left, and the others share the rest.

use super::{
    Layout, Room,
    fit::widen,
    plan::{Axis, along},
    pull::{Edge, Pull, follow, pulled_edge},
    segment::Segment,
    splits::{Line, Splits},
};
use crate::geometry::Rect;

/// With more windows, the last ones would be too small to use: they share a grid.
const MOST_WINDOWS: usize = 7;
/// The shares of a cut that nobody pulled.
const HALVES: [i32; 2] = [1, 1];

/// The room of a window and of all those after it, cut between them.
struct Cut {
    axis: Axis,
    region: Rect,
    /// The window, then the rest.
    parts: Vec<Segment>,
}

impl Room {
    pub(super) fn is_spiral(&self) -> bool {
        self.layout == Layout::Dwindle && self.count <= MOST_WINDOWS
    }

    pub(super) fn spiral(&self, splits: &Splits) -> Vec<Rect> {
        let cuts = self.cuts(splits);
        let last = cuts
            .last()
            .map_or(Some(self.area), |cut| cut.rest(self.gap.0));
        let whole = |region: Rect| {
            let side = |segment: Segment| segment.split(1, self.gap).into_iter().next();
            let (across, down) = (Segment::horizontal(region), Segment::vertical(region));
            Some(Axis::Across.rect(side(across)?, side(down)?))
        };
        cuts.iter()
            .filter_map(|cut| {
                let aside = cut.axis.other().of(cut.region).split(1, self.gap);
                Some(cut.axis.rect(*cut.parts.first()?, *aside.first()?))
            })
            .chain(last.and_then(whole).filter(|_| self.count > 0))
            .collect()
    }

    fn cuts(&self, splits: &Splits) -> Vec<Cut> {
        let gap = self.gap.0;
        // A pulled border must not turn the cuts after it: the directions are those of equal shares.
        let (mut region, mut equal) = (self.area, self.area);
        let mut cuts = Vec::new();
        for order in 1..self.count {
            let axis = Axis::long_side(equal);
            let cut = |place: Rect, weights: &[i32]| Cut {
                axis,
                region: place,
                parts: axis.of(place).share(weights, self.gap),
            };
            equal = cut(equal, &HALVES).rest(gap).unwrap_or(equal);
            let pulled = splits.weights(Line::Stack(order - 1), HALVES.len());
            let real = cut(region, &pulled.unwrap_or_else(|| HALVES.to_vec()));
            region = real.rest(gap).unwrap_or(region);
            cuts.push(real);
        }
        cuts
    }

    /// The least length of the windows from `first` on, with the gaps between them.
    fn least_from(&self, cuts: &[Cut], first: usize, axis: Axis, least: &[(i32, i32)]) -> i32 {
        let own = |window: usize| least.get(window).map_or(0, |size| along(axis, *size));
        let innermost = self.count.saturating_sub(1);
        (first..innermost)
            .rev()
            .fold(own(innermost), |rest, window| {
                match cuts.get(window).filter(|cut| cut.axis == axis) {
                    Some(_) => own(window).saturating_add(self.gap.0).saturating_add(rest),
                    None => own(window).max(rest),
                }
            })
    }

    /// From the largest cut to the smallest: each one leaves enough room for all those after it.
    pub(super) fn fit_spiral(&self, splits: &Splits, least: &[(i32, i32)]) -> Splits {
        let mut fitted = splits.clone();
        for level in 0..self.count.saturating_sub(1) {
            let cuts = self.cuts(&fitted);
            let Some(cut) = cuts.get(level) else { break };
            let sizes = [
                least.get(level).map_or(0, |size| along(cut.axis, *size)),
                self.least_from(&cuts, level + 1, cut.axis, least),
            ];
            if let Some(lengths) = widen(&cut.parts, &sizes) {
                fitted.set(Line::Stack(level), lengths);
            }
        }
        fitted
    }

    /// The cut whose border the user pulls: the one after the window, or the nearest one before it.
    pub(super) fn pull_spiral(
        &self,
        splits: &Splits,
        pull: &Pull,
        least: &[(i32, i32)],
    ) -> Option<Splits> {
        let cuts = self.cuts(splits);
        let mut pulled = None;
        for axis in [Axis::Across, Axis::Down] {
            let Some(edge) = pulled_edge(axis.of(pull.before), axis.of(pull.now)) else {
                continue;
            };
            let (level, part) = match edge {
                Edge::End(_) => (Some(pull.window), 0),
                Edge::Start(_) => {
                    let mut before = cuts.iter().take(pull.window);
                    (before.rposition(|cut| cut.axis == axis), 1)
                }
            };
            let Some(level) = level else { continue };
            let Some(cut) = cuts.get(level).filter(|cut| cut.axis == axis) else {
                continue;
            };
            let sizes = [
                least.get(level).map_or(0, |size| along(axis, *size)),
                self.least_from(&cuts, level + 1, axis, least),
            ];
            if let Some(lengths) = follow(&cut.parts, part, edge, &sizes) {
                pulled
                    .get_or_insert_with(|| splits.clone())
                    .set(Line::Stack(level), lengths);
            }
        }
        pulled
    }
}

impl Cut {
    /// The region of the windows after this one, with the gap around it.
    fn rest(&self, gap: i32) -> Option<Rect> {
        let part = self.parts.get(1)?;
        let whole = self.axis.of(self.region);
        // Windows without room for the gaps are closer to each other.
        let between = part.start.saturating_sub(self.parts.first()?.end());
        let start = part.start.saturating_sub(gap.min(between));
        let end = part.end().saturating_add(gap).min(whole.end());
        let rest = Segment {
            start,
            length: end.saturating_sub(start),
        };
        Some(self.axis.rect(rest, self.axis.other().of(self.region)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::Gap;

    const AREA: Rect = Rect::new(0, 0, 1000, 600);

    const fn room(count: usize, gap: i32) -> Room {
        Room {
            layout: Layout::Dwindle,
            count,
            area: AREA,
            gap: Gap(gap),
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
        splits.set(Line::Stack(0), vec![700, 300]);
        splits.set(Line::Stack(1), vec![200, 400]);
        room(3, 0).close(&mut splits, 0);
        let windows = room(2, 0).windows(&splits);
        assert_eq!(windows.first().map(|first| first.width), Some(333));
    }
}
