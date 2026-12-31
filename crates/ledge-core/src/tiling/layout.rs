//! The layouts, and the rectangles they give.

use std::iter;

use super::{Gaps, Room, Splits};
use crate::geometry::Rect;

choices! {
    /// How windows share a work area. The first one is where a screen starts.
    Layout {
        Dwindle => "Spiral",
        Columns => "Columns",
        Rows => "Rows",
        MainStack => "Main and stack",
        WideMain => "Wide main and stack",
        Centre => "Main in the centre",
        Grid => "Grid",
        /// Every window fills the screen, one in front of the others.
        Monocle => "One at a time",
        /// Columns on a strip longer than the screen.
        Scroller => "Scrolling columns",
    }
}

impl Layout {
    /// The layout of a screen until the user chooses another one.
    pub const START: Self = Self::Dwindle;

    pub(super) const fn next(self) -> Self {
        match self {
            Self::Dwindle => Self::Columns,
            Self::Columns => Self::Rows,
            Self::Rows => Self::MainStack,
            Self::MainStack => Self::WideMain,
            Self::WideMain => Self::Centre,
            Self::Centre => Self::Grid,
            Self::Grid => Self::Monocle,
            Self::Monocle => Self::Scroller,
            Self::Scroller => Self::Dwindle,
        }
    }

    /// Whether each window has a place where no other one is.
    #[must_use]
    pub const fn keeps_apart(self) -> bool {
        !matches!(self, Self::Monocle | Self::Scroller)
    }

    /// Whether some windows have a main area of their own.
    #[must_use]
    pub const fn has_main(self) -> bool {
        matches!(self, Self::MainStack | Self::WideMain | Self::Centre)
    }

    /// The layouts that place `count` windows each in its own way: two windows side by side are the same in
    /// columns and in a grid.
    #[must_use]
    pub fn distinct(count: usize, area: Rect) -> Vec<Self> {
        let mut known: Vec<(Self, Vec<Rect>)> = Vec::new();
        for &layout in Self::ALL {
            let windows = layout.arrange(count, area, Gaps::default());
            if known.iter().all(|(_, other)| *other != windows) {
                known.push((layout, windows));
            }
        }
        known.into_iter().map(|(layout, _)| layout).collect()
    }

    /// The next layout that changes something for these windows.
    #[must_use]
    pub fn next_for(self, count: usize, area: Rect) -> Self {
        let current = self.arrange(count, area, Gaps::default());
        iter::successors(Some(self.next()), |layout| Some(layout.next()))
            .take(Self::ALL.len())
            .find(|layout| layout.arrange(count, area, Gaps::default()) != current)
            .unwrap_or(self)
    }

    /// One rectangle per window, inside `area`. In a portrait area the main window is on top and the grid has more
    /// rows than columns.
    #[must_use]
    pub fn arrange(self, count: usize, area: Rect, gaps: Gaps) -> Vec<Rect> {
        let room = Room {
            layout: self,
            count,
            mains: 1,
            area,
            gaps,
        };
        room.windows(&Splits::default())
    }
}
