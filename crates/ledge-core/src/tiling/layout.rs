//! The layouts, and the rectangles they give.

use std::iter;

use serde::{Deserialize, Serialize};

use super::{Room, Splits};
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
        let room = Room {
            layout: self,
            count,
            area,
            gap,
        };
        room.windows(&Splits::default())
    }
}
