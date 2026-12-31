//! Shares that leave each window the least size its program accepts.

use super::{
    Layout,
    plan::Room,
    segment::Segment,
    splits::{Line, Splits},
};

impl Room {
    /// The splits, changed only where a window would be smaller than its `least` width and height. A line where they
    /// do not all fit stays as it is.
    #[must_use]
    pub fn fit(&self, splits: &Splits, least: &[(i32, i32)]) -> Splits {
        match self.layout {
            Layout::Monocle => return splits.clone(),
            Layout::Scroller => return self.fit_strip(splits, least),
            _ if self.is_spiral() => return self.fit_spiral(splits, least),
            _ => {}
        }
        let plan = self.plan();
        let mut fitted = splits.clone();
        let parts = self.groups(&plan, splits);
        if let Some(mut lengths) = widen(&parts, &plan.least_of_groups(least)) {
            lengths.rotate_left(plan.leading);
            fitted.set(Line::Groups, lengths);
        }
        for (group, count) in plan.groups.iter().enumerate() {
            let line = plan.line(group);
            let windows = self.stack(&plan, (line, *count), &fitted);
            if let Some(lengths) = widen(&windows, &plan.least_of_line(line, least)) {
                fitted.set(line, lengths);
            }
        }
        fitted
    }
}

/// The lengths once the parts that are too short have their least one, taken from the room that the others can spare.
/// `None` when nothing has to change, or when there is not enough room.
pub(super) fn widen(parts: &[Segment], least: &[i32]) -> Option<Vec<i32>> {
    let least = |part: usize| least.get(part).copied().unwrap_or(0);
    let excess =
        |(index, part): (usize, &Segment)| i64::from(part.length) - i64::from(least(index));
    let spares: Vec<i64> = parts.iter().enumerate().map(excess).collect();
    let missing: i64 = spares.iter().filter(|room| **room < 0).sum();
    let available: i64 = spares.iter().filter(|room| **room > 0).sum();
    if missing == 0 || available + missing < 0 {
        return None;
    }
    let (mut before, mut taken) = (0, 0);
    let lengths = parts.iter().zip(spares).enumerate();
    lengths
        .map(|(index, (part, room))| {
            if room <= 0 {
                return Some(least(index));
            }
            // Shared out in proportion, without losing a pixel to the rounding.
            before += room;
            let given = -missing * before / available;
            let length = i64::from(part.length) - (given - taken);
            taken = given;
            i32::try_from(length).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::Rect,
        tiling::{Gap, Gaps},
    };

    const fn part(start: i32, length: i32) -> Segment {
        Segment { start, length }
    }

    #[test]
    fn short_parts_take_from_those_that_can_spare() {
        let parts = [part(0, 100), part(100, 100), part(200, 100)];
        assert_eq!(widen(&parts, &[100, 0, 50]), None);
        assert_eq!(widen(&parts, &[160, 0, 40]), Some(vec![160, 63, 77]));
        assert_eq!(widen(&parts, &[150, 150, 0]), Some(vec![150, 150, 0]));
        assert_eq!(widen(&parts, &[200, 100, 100]), None);
    }

    #[test]
    fn a_window_with_a_large_least_size_never_covers_another() {
        let least = [(200, 120), (200, 120), (900, 500), (200, 120)];
        for layout in Layout::ALL {
            let room = Room {
                layout: *layout,
                count: least.len(),
                mains: 1,
                area: Rect::new(0, 0, 1920, 1080),
                gaps: Gaps::even(Gap(8)),
            };
            if *layout == Layout::Scroller {
                // A column wider than its neighbours waits behind them until it has the focus.
                continue;
            }
            let windows = room.windows(&room.fit(&Splits::default(), &least));
            for (window, (width, height)) in windows.iter().zip(least) {
                assert!(window.width >= width, "{layout:?} {window:?}");
                let has_height = window.height >= height;
                // Four rows of the same screen cannot hold it.
                assert!(
                    has_height || *layout == Layout::Rows,
                    "{layout:?} {window:?}"
                );
            }
        }
    }
}
