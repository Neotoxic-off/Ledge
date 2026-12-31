//! One dimension of a rectangle.

use super::Gap;
use crate::geometry::{Rect, to_pixels};

#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    pub(super) start: i32,
    pub(super) length: i32,
}

impl Segment {
    pub(super) const fn horizontal(rect: Rect) -> Self {
        Self {
            start: rect.x,
            length: rect.width,
        }
    }

    pub(super) const fn vertical(rect: Rect) -> Self {
        Self {
            start: rect.y,
            length: rect.height,
        }
    }

    /// Equal parts with `gap` between them.
    pub(super) fn split(self, parts: usize, gap: Gap) -> Vec<Self> {
        self.share(&vec![1; parts], gap)
    }

    /// Parts as long as their weights ask, with `gap` between them. The gap shrinks when there is no room for it.
    /// Weights that add up to the room left by the gaps are the exact lengths.
    pub(super) fn share(self, weights: &[i32], gap: Gap) -> Vec<Self> {
        let length = i64::from(self.length.max(0));
        let spacing = self.spacing(weights.len(), gap);
        let between = i64::try_from(weights.len().saturating_sub(1)).unwrap_or(i64::MAX);
        let usable = length - spacing * between;
        let total = weights.iter().copied().map(i64::from).sum::<i64>().max(1);
        let mut origin = i64::from(self.start);
        let mut weight_before = 0;
        weights
            .iter()
            .map(|weight| {
                let start = usable * weight_before / total;
                weight_before += i64::from(*weight);
                let end = usable * weight_before / total;
                let part = Self {
                    start: to_pixels(origin + start),
                    length: to_pixels(end - start),
                };
                origin += spacing;
                part
            })
            .collect()
    }

    /// What is left inside a `gap` on both sides, with room for `parts` windows.
    pub(super) fn inside(self, parts: usize, gap: Gap) -> Self {
        let spacing = self.spacing(parts, gap);
        Self {
            start: to_pixels(i64::from(self.start) + spacing),
            length: to_pixels(i64::from(self.length.max(0)) - 2 * spacing),
        }
    }

    /// The gap, or less when `parts` windows with gaps between and around them would disappear.
    fn spacing(self, parts: usize, gap: Gap) -> i64 {
        let count = i64::try_from(parts).unwrap_or(i64::MAX - 1);
        let most = (i64::from(self.length) - count).max(0) / (count + 1);
        i64::from(gap.0.max(0)).min(most)
    }

    /// From the start of the first segment to the end of the last one.
    pub(super) fn join(parts: &[Self]) -> Self {
        let start = parts.first().map_or(0, |part| part.start);
        let end = parts.last().map_or(start, |part| part.end());
        Self {
            start,
            length: end.saturating_sub(start),
        }
    }

    pub(super) const fn end(self) -> i32 {
        self.start.saturating_add(self.length)
    }

    pub(super) const fn overlaps(self, other: Self) -> bool {
        self.start < other.end() && other.start < self.end()
    }

    /// Twice the centre, to stay in whole numbers.
    pub(super) fn double_centre(self) -> i64 {
        2 * i64::from(self.start) + i64::from(self.length)
    }
}
