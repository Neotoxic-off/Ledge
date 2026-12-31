//! How a layout cuts a work area: groups that follow each other, then windows inside each group.

use super::{
    Direction, Gaps, Layout,
    segment::Segment,
    splits::{Line, Splits},
};
use crate::geometry::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Axis {
    Across,
    Down,
}

impl Axis {
    pub(super) const fn long_side(area: Rect) -> Self {
        if area.is_portrait() {
            Self::Down
        } else {
            Self::Across
        }
    }

    pub(super) const fn other(self) -> Self {
        match self {
            Self::Across => Self::Down,
            Self::Down => Self::Across,
        }
    }

    pub(super) const fn of(self, rect: Rect) -> Segment {
        match self {
            Self::Across => Segment::horizontal(rect),
            Self::Down => Segment::vertical(rect),
        }
    }

    pub(super) const fn rect(self, along: Segment, aside: Segment) -> Rect {
        match self {
            Self::Across => Rect::new(along.start, aside.start, along.length, aside.length),
            Self::Down => Rect::new(aside.start, along.start, aside.length, along.length),
        }
    }
}

/// Windows that share a work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub layout: Layout,
    pub count: usize,
    /// How many windows are in the main area, in the layouts that have one.
    pub mains: usize,
    pub area: Rect,
    pub gaps: Gaps,
}

impl Room {
    /// One rectangle per window, inside the area.
    #[must_use]
    pub fn windows(&self, splits: &Splits) -> Vec<Rect> {
        match self.layout {
            Layout::Monocle => vec![self.inside(); self.count],
            Layout::Scroller => self.strip(splits),
            _ if self.is_spiral() => self.spiral(splits),
            _ => self.grouped(splits),
        }
    }

    fn grouped(&self, splits: &Splits) -> Vec<Rect> {
        let plan = self.plan();
        let mut parts = self.groups(&plan, splits);
        parts.rotate_left(plan.leading);
        plan.groups
            .iter()
            .zip(parts)
            .enumerate()
            .flat_map(|(group, (count, part))| {
                self.stack(&plan, (plan.line(group), *count), splits)
                    .into_iter()
                    .map(move |window| plan.axis.rect(part, window))
            })
            .collect()
    }

    /// The area without the gap around the windows.
    pub(super) fn inside(&self) -> Rect {
        let side = |axis: Axis| axis.of(self.area).inside(self.count, self.gaps.outer);
        Axis::Across.rect(side(Axis::Across), side(Axis::Down))
    }

    /// Keeps the sizes of the other windows in proportion when one leaves. To call before it is counted out.
    pub fn close(&self, splits: &mut Splits, window: usize) {
        match self.layout {
            Layout::Columns | Layout::Rows => splits.remove(Line::Groups, window),
            Layout::Dwindle => {
                splits.tree.resize(self.count);
                splits.tree.remove(window);
            }
            Layout::Scroller => splits.strip.remove(window),
            // The rows of a grid are filled again from the first one: their columns stay.
            Layout::Grid | Layout::Monocle => {}
            Layout::MainStack | Layout::WideMain | Layout::Centre => {
                // The first window of the stack takes the place of a main one.
                let has_stack = self.count > self.mains;
                let left = if has_stack {
                    window.max(self.mains)
                } else {
                    window
                };
                if let Some((group, place)) = self.plan().locate(left) {
                    splits.remove(Line::Stack(group), place);
                }
            }
        }
    }

    /// Makes a place on one side of a window, and returns its position in the order. To call before the new window is
    /// counted. The spiral cuts the place of the window in two; the other layouts only follow the order.
    pub fn open(&self, splits: &mut Splits, window: usize, side: Direction) -> usize {
        let place = window + usize::from(side.sign() > 0);
        match self.layout {
            Layout::Columns | Layout::Rows => splits.insert(Line::Groups, place),
            Layout::Dwindle => {
                splits.tree.resize(self.count);
                splits.tree.split(window, Some(side.axis()));
            }
            Layout::Scroller => splits.strip.insert(place),
            _ => {}
        }
        place
    }

    /// The groups in their order on the screen.
    pub(super) fn groups(&self, plan: &Plan, splits: &Splits) -> Vec<Segment> {
        let side = plan.axis.of(self.inside());
        if let Some(mut weights) = splits.weights(Line::Groups, plan.groups.len()) {
            weights.rotate_right(plan.leading);
            return side.share(&weights, self.gaps.inner);
        }
        let mut units = plan.units.clone();
        units.rotate_right(plan.leading);
        let parts = side.split(units.iter().sum(), self.gaps.inner);
        let mut rest = parts.as_slice();
        units
            .into_iter()
            .map(|count| {
                let (group, after) = rest.split_at(count);
                rest = after;
                Segment::join(group)
            })
            .collect()
    }

    /// The windows of a line that is not the one of the groups.
    pub(super) fn stack(
        &self,
        plan: &Plan,
        (line, count): (Line, usize),
        splits: &Splits,
    ) -> Vec<Segment> {
        let side = plan.axis.other().of(self.inside());
        match splits.weights(line, count) {
            Some(weights) => side.share(&weights, self.gaps.inner),
            None => side.split(count, self.gaps.inner),
        }
    }

    pub(super) fn plan(&self) -> Plan {
        let (count, long_side) = (self.count, Axis::long_side(self.area));
        let mains = self.mains.max(1);
        let stack = count.saturating_sub(mains);
        match self.layout {
            Layout::Rows => Plan::equal(Axis::Down, vec![1; count]),
            Layout::Grid | Layout::Dwindle => Plan {
                is_grid: true,
                ..Plan::equal(Axis::Down, grid_rows(count, long_side))
            },
            Layout::MainStack | Layout::WideMain | Layout::Centre if stack == 0 && count > 0 => {
                Plan::equal(long_side, vec![count])
            }
            Layout::Centre if stack > 1 => {
                let after = stack.div_ceil(2);
                Plan {
                    units: vec![2, 1, 1],
                    leading: 1,
                    ..Plan::equal(long_side, vec![mains, after, stack - after])
                }
            }
            Layout::MainStack | Layout::Centre if stack > 0 => {
                Plan::equal(long_side, vec![mains, stack])
            }
            Layout::WideMain if stack > 0 => Plan {
                units: vec![2, 1],
                ..Plan::equal(long_side, vec![mains, stack])
            },
            _ => Plan::equal(Axis::Across, vec![1; count]),
        }
    }
}

pub(super) struct Plan {
    /// The direction in which the groups follow each other. Their windows follow the other one.
    pub(super) axis: Axis,
    /// How many windows each group holds, in the order of the windows.
    pub(super) groups: Vec<usize>,
    /// How many equal parts of the area each group takes.
    units: Vec<usize>,
    /// How many of the last groups are shown before the first one.
    pub(super) leading: usize,
    is_grid: bool,
}

impl Plan {
    fn equal(axis: Axis, groups: Vec<usize>) -> Self {
        Self {
            axis,
            units: vec![1; groups.len()],
            groups,
            leading: 0,
            is_grid: false,
        }
    }

    pub(super) fn line(&self, group: usize) -> Line {
        match self.groups.get(group) {
            Some(count) if self.is_grid => Line::Row(*count),
            _ => Line::Stack(group),
        }
    }

    /// The group of a window and its position there.
    pub(super) fn locate(&self, window: usize) -> Option<(usize, usize)> {
        let mut place = window;
        for (group, count) in self.groups.iter().enumerate() {
            if place < *count {
                return Some((group, place));
            }
            place -= count;
        }
        None
    }
}

/// How many windows each row of a grid holds. The first rows take one more when the count is not a multiple.
fn grid_rows(count: usize, long_side: Axis) -> Vec<usize> {
    let floor = count.isqrt();
    let most = floor + usize::from(floor * floor < count);
    let rows = match long_side {
        Axis::Down => most,
        Axis::Across => count.checked_div(most).map_or(0, |_| count.div_ceil(most)),
    };
    (0..rows)
        .map(|row| count / rows + usize::from(row < count % rows))
        .collect()
}

/// The size of a window in one direction.
pub(super) const fn along(axis: Axis, (width, height): (i32, i32)) -> i32 {
    match axis {
        Axis::Across => width,
        Axis::Down => height,
    }
}
