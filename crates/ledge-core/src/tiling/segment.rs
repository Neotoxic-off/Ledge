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

    /// Equal parts with `gap` between and around them.
    pub(super) fn split(self, parts: usize, gap: Gap) -> Vec<Self> {
        self.share(&vec![1; parts], gap)
    }

    /// Parts as long as their weights ask, with `gap` between and around them. The gap shrinks when there is no room
    /// for it. Weights that add up to the room left by the gaps are the exact lengths.
    pub(super) fn share(self, weights: &[i32], gap: Gap) -> Vec<Self> {
        let count = i64::try_from(weights.len()).unwrap_or(i64::MAX - 1);
        let length = i64::from(self.length.max(0));
        let room_for_gaps = (length - count).max(0) / (count + 1);
        let spacing = i64::from(gap.0.max(0)).min(room_for_gaps);
        let usable = length - spacing * (count + 1);
        let total = weights.iter().copied().map(i64::from).sum::<i64>().max(1);
        let mut origin = i64::from(self.start);
        let mut weight_before = 0;
        weights
            .iter()
            .map(|weight| {
                origin += spacing;
                let start = usable * weight_before / total;
                weight_before += i64::from(*weight);
                let end = usable * weight_before / total;
                Self {
                    start: to_pixels(origin + start),
                    length: to_pixels(end - start),
                }
            })
            .collect()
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
