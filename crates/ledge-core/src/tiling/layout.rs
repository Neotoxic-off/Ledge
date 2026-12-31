//! The layouts, and the rectangles they give.

use std::{iter, slice};

use serde::{Deserialize, Serialize};

use super::segment::{Segment, cross};
use crate::geometry::Rect;

/// Space between the windows and around them, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gap(pub i32);

impl Gap {
    pub const MAX: Self = Self(48);
}

impl Default for Gap {
    fn default() -> Self {
        Self(8)
    }
}

choices! {
    /// How windows share a work area.
    Layout {
        Columns => "Columns",
        Rows => "Rows",
        MainStack => "Main and stack",
        WideMain => "Wide main and stack",
        Centre => "Main in the centre",
        Grid => "Grid",
    }
}

impl Layout {
    /// The layout to start with in a work area.
    #[must_use]
    pub const fn preferred(area: Rect) -> Self {
        if area.is_portrait() {
            Self::Rows
        } else {
            Self::Columns
        }
    }

    pub(super) const fn next(self) -> Self {
        match self {
            Self::Columns => Self::Rows,
            Self::Rows => Self::MainStack,
            Self::MainStack => Self::WideMain,
            Self::WideMain => Self::Centre,
            Self::Centre => Self::Grid,
            Self::Grid => Self::Columns,
        }
    }

    /// The layouts that place `count` windows each in its own way: two windows side by side are the same in
    /// columns and in a grid.
    #[must_use]
    pub fn distinct(count: usize, area: Rect) -> Vec<Self> {
        let mut known: Vec<(Self, Vec<Rect>)> = Vec::new();
        for &layout in Self::ALL {
            let windows = layout.arrange(count, area, Gap::default());
            if known.iter().all(|(_, other)| *other != windows) {
                known.push((layout, windows));
            }
        }
        known.into_iter().map(|(layout, _)| layout).collect()
    }

    /// The next layout that changes something for these windows.
    #[must_use]
    pub fn next_for(self, count: usize, area: Rect) -> Self {
        let current = self.arrange(count, area, Gap::default());
        iter::successors(Some(self.next()), |layout| Some(layout.next()))
            .take(Self::ALL.len())
            .find(|layout| layout.arrange(count, area, Gap::default()) != current)
            .unwrap_or(self)
    }

    /// One rectangle per window, inside `area`. In a portrait area the main window is on top and the grid has more
    /// rows than columns.
    #[must_use]
    pub fn arrange(self, count: usize, area: Rect, gap: Gap) -> Vec<Rect> {
        let (across, down) = (Segment::horizontal(area), Segment::vertical(area));
        match self {
            Self::Columns => cross(&across.split(count, gap), &down.split(1, gap)),
            Self::Rows => cross(&across.split(1, gap), &down.split(count, gap)),
            Self::MainStack => main_and_stack(count, area, gap, HALF),
            Self::WideMain => main_and_stack(count, area, gap, TWO_THIRDS),
            Self::Centre => centre(count, area, gap),
            Self::Grid => grid(count, area, gap),
        }
    }
}

/// How many of the equal parts of a work area the main window takes.
#[derive(Clone, Copy)]
struct Share {
    main: usize,
    parts: usize,
}

const HALF: Share = Share { main: 1, parts: 2 };
const TWO_THIRDS: Share = Share { main: 2, parts: 3 };

fn main_and_stack(count: usize, area: Rect, gap: Gap, share: Share) -> Vec<Rect> {
    if count < 2 {
        return Layout::Columns.arrange(count, area, gap);
    }
    let parts = long_side(area).split(share.parts, gap);
    let mut windows = stack(Segment::join(&parts[..share.main]), 1, area, gap);
    windows.extend(stack(
        Segment::join(&parts[share.main..]),
        count - 1,
        area,
        gap,
    ));
    windows
}

/// The main window between two stacks, or the main and stack layout when there is one side only.
fn centre(count: usize, area: Rect, gap: Gap) -> Vec<Rect> {
    if count < 3 {
        return main_and_stack(count, area, gap, HALF);
    }
    let parts = long_side(area).split(4, gap);
    let after = (count - 1).div_ceil(2);
    let mut windows = stack(Segment::join(&parts[1..3]), 1, area, gap);
    windows.extend(stack(parts[3], after, area, gap));
    windows.extend(stack(parts[0], count - 1 - after, area, gap));
    windows
}

fn long_side(area: Rect) -> Segment {
    if area.is_portrait() {
        Segment::vertical(area)
    } else {
        Segment::horizontal(area)
    }
}

/// Windows that share one part of the long side, one after the other along the short side.
fn stack(part: Segment, count: usize, area: Rect, gap: Gap) -> Vec<Rect> {
    let part = slice::from_ref(&part);
    if area.is_portrait() {
        cross(&Segment::horizontal(area).split(count, gap), part)
    } else {
        cross(part, &Segment::vertical(area).split(count, gap))
    }
}

fn grid(count: usize, area: Rect, gap: Gap) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let floor = count.isqrt();
    let long_side = floor + usize::from(floor * floor < count);
    let rows = if area.is_portrait() {
        long_side
    } else {
        count.div_ceil(long_side)
    };
    // The first rows take one more window when the count is not a multiple.
    let (base, extra) = (count / rows, count % rows);
    Segment::vertical(area)
        .split(rows, gap)
        .iter()
        .enumerate()
        .flat_map(|(index, row)| {
            let columns = base + usize::from(index < extra);
            let segments = Segment::horizontal(area).split(columns, gap);
            cross(&segments, slice::from_ref(row))
        })
        .collect()
}
