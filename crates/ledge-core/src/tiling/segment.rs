//! One dimension of a rectangle.

use super::Gap;
use crate::geometry::{Rect, to_pixels};

#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    start: i32,
    length: i32,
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

    /// Equal parts with `gap` between and around them. The gap shrinks when there is no room for it.
    pub(super) fn split(self, parts: usize, gap: Gap) -> Vec<Self> {
        let count = i64::try_from(parts).unwrap_or(i64::MAX - 1);
        if count == 0 {
            return Vec::new();
        }
        let length = i64::from(self.length.max(0));
        let room_for_gaps = (length - count).max(0) / (count + 1);
        let spacing = i64::from(gap.0.max(0)).min(room_for_gaps);
        let usable = length - spacing * (count + 1);
        (0..count)
            .map(|index| {
                let start = usable * index / count;
                let end = usable * (index + 1) / count;
                Self {
                    start: to_pixels(i64::from(self.start) + spacing * (index + 1) + start),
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

    const fn end(self) -> i32 {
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

/// One rectangle per column in each row, row after row.
pub(super) fn cross(columns: &[Segment], rows: &[Segment]) -> Vec<Rect> {
    rows.iter()
        .flat_map(|row| {
            columns
                .iter()
                .map(|column| Rect::new(column.start, row.start, column.length, row.length))
        })
        .collect()
}
