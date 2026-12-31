//! What a border pulled by the user does to the splits.

use super::{
    Direction, Layout,
    plan::{Axis, Plan, Room, along},
    segment::Segment,
    splits::{Line, Splits},
};
use crate::geometry::Rect;

/// A window that the user resizes: its position in the order, its rectangle at the start and now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pull {
    pub window: usize,
    pub before: Rect,
    pub now: Rect,
}

/// The side that moved, and where it is now.
#[derive(Debug, Clone, Copy)]
pub(super) enum Edge {
    Start(i32),
    End(i32),
}

/// True when the user pulled a border: one side of the window stayed in place, the other did not.
#[must_use]
pub fn is_resize(before: Rect, now: Rect) -> bool {
    [Axis::Across, Axis::Down]
        .into_iter()
        .any(|axis| pulled_edge(axis.of(before), axis.of(now)).is_some())
}

pub(super) const fn pulled_edge(before: Segment, now: Segment) -> Option<Edge> {
    match (before.start == now.start, before.end() == now.end()) {
        (false, true) => Some(Edge::Start(now.start)),
        (true, false) => Some(Edge::End(now.end())),
        _ => None,
    }
}

impl Room {
    /// The splits once the borders have followed the pull, or `None` when no other window is behind the pulled border.
    /// `least` holds the smallest width and height of each window, where the split stops.
    #[must_use]
    pub fn pull(&self, splits: &Splits, pull: &Pull, least: &[(i32, i32)]) -> Option<Splits> {
        match self.layout {
            Layout::Monocle => return None,
            Layout::Scroller => return self.pull_strip(splits, pull, least),
            _ => {}
        }
        if self.is_spiral() {
            // The cuts after the border may need other shares in their new room.
            return Some(self.fit(&self.pull_spiral(splits, pull, least)?, least));
        }
        let plan = self.plan();
        let (group, place) = plan.locate(pull.window)?;
        let edge = |axis: Axis| pulled_edge(axis.of(pull.before), axis.of(pull.now));

        let groups = edge(plan.axis).and_then(|edge| {
            let position = (group + plan.leading) % plan.groups.len();
            let least = plan.least_of_groups(least);
            let mut lengths = follow(&self.groups(&plan, splits), position, edge, &least)?;
            lengths.rotate_left(plan.leading);
            Some((Line::Groups, lengths))
        });
        let stack = edge(plan.axis.other()).and_then(|edge| {
            let line = plan.line(group);
            let least = plan.least_of_line(line, least);
            let windows = self.stack(&plan, (line, *plan.groups.get(group)?), splits);
            Some((line, follow(&windows, place, edge, &least)?))
        });

        let has_line = groups.is_some() || stack.is_some();
        let mut pulled = splits.clone();
        for (line, lengths) in groups.into_iter().chain(stack) {
            pulled.set(line, lengths);
        }
        has_line.then_some(pulled)
    }

    /// The splits once the border next to a window moved by `step` pixels: the one on the right or below, or the
    /// opposite one when that is the side of the screen.
    #[must_use]
    pub fn nudge(
        &self,
        splits: &Splits,
        window: usize,
        (direction, step): (Direction, i32),
        least: &[(i32, i32)],
    ) -> Option<Splits> {
        let before = *self.windows(splits).get(window)?;
        let axis = direction.axis();
        let (along, aside) = (axis.of(before), axis.other().of(before));
        let distance = direction.sign() * step;
        let far = Segment {
            length: along.length + distance,
            ..along
        };
        let near = Segment {
            start: along.start + distance,
            length: along.length - distance,
        };
        [far, near].into_iter().find_map(|now| {
            let pull = Pull {
                window,
                before,
                now: axis.rect(now, aside),
            };
            self.pull(splits, &pull, least)
        })
    }
}

impl Plan {
    /// The least length of each group along the axis, in the order of the screen.
    pub(super) fn least_of_groups(&self, least: &[(i32, i32)]) -> Vec<i32> {
        let mut lengths = vec![0; self.groups.len()];
        for (window, size) in least.iter().enumerate() {
            if let Some((group, _)) = self.locate(window) {
                lengths[group] = lengths[group].max(along(self.axis, *size));
            }
        }
        lengths.rotate_right(self.leading);
        lengths
    }

    /// The least length of each place of a line, in every group that follows it.
    pub(super) fn least_of_line(&self, line: Line, least: &[(i32, i32)]) -> Vec<i32> {
        let mut lengths = Vec::new();
        for (window, size) in least.iter().enumerate() {
            if let Some((group, place)) = self.locate(window)
                && self.line(group) == line
            {
                lengths.resize(lengths.len().max(place + 1), 0);
                lengths[place] = lengths[place].max(along(self.axis.other(), *size));
            }
        }
        lengths
    }
}

/// The lengths of the parts once the border next to `position` went to `edge`. Only the two parts that share the border
/// change. `None` at the side of the screen.
pub(super) fn follow(
    parts: &[Segment],
    position: usize,
    edge: Edge,
    least: &[i32],
) -> Option<Vec<i32>> {
    let first = match edge {
        Edge::Start(_) => position.checked_sub(1)?,
        Edge::End(_) => position,
    };
    let (before, after) = (parts.get(first)?, parts.get(first + 1)?);
    let least = |part: usize| least.get(part).copied().unwrap_or(0);
    let spacing = after.start - before.end();
    let wanted = match edge {
        Edge::Start(start) => start.saturating_sub(spacing),
        Edge::End(end) => end,
    };
    // Parts that are already too small for their windows can grow, and do not jump.
    let lowest = (before.start + least(first)).min(before.end());
    let highest = (after.end() - spacing - least(first + 1)).max(before.end());
    let end = wanted.clamp(lowest, highest);

    let mut lengths: Vec<i32> = parts.iter().map(|part| part.length).collect();
    lengths[first] = end - before.start;
    lengths[first + 1] = after.end() - spacing - end;
    Some(lengths)
}
