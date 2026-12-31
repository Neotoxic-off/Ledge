//! Where the characters of a laid out text are, for carets, selections and clicks.

use std::ops::Range;

use windows::{
    Win32::Graphics::DirectWrite::{
        DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS, IDWriteTextLayout,
    },
    core::BOOL,
};

use super::Rect;
use crate::Result;

/// A text laid out in an area. Positions are byte offsets in the text, always between two
/// characters; areas have the origin of the canvas.
pub struct TextMap<'text> {
    text: &'text str,
    pub(super) layout: IDWriteTextLayout,
    pub(super) origin: (f32, f32),
}

impl<'text> TextMap<'text> {
    pub(super) const fn new(
        text: &'text str,
        layout: IDWriteTextLayout,
        origin: (f32, f32),
    ) -> Self {
        Self {
            text,
            layout,
            origin,
        }
    }

    /// Moves the text without laying it out again.
    pub const fn move_to(&mut self, x: f32, y: f32) {
        self.origin = (x, y);
    }

    /// Height of the lines.
    ///
    /// # Errors
    /// Fails when `DirectWrite` cannot lay out the text.
    pub fn height(&self) -> Result<f32> {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` outlives the call, which only writes to it.
        unsafe { self.layout.GetMetrics(&raw mut metrics) }?;
        Ok(metrics.height)
    }

    /// The position nearest to a point, even outside the text.
    ///
    /// # Errors
    /// Fails when `DirectWrite` cannot lay out the text.
    pub fn position_at(&self, x: f32, y: f32) -> Result<usize> {
        let mut is_after = BOOL(0);
        let mut is_inside = BOOL(0);
        let mut character = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the three results outlive the call, which only writes to them.
        unsafe {
            self.layout.HitTestPoint(
                x - self.origin.0,
                y - self.origin.1,
                &raw mut is_after,
                &raw mut is_inside,
                &raw mut character,
            )
        }?;
        let length = if is_after.as_bool() {
            character.length
        } else {
            0
        };
        Ok(byte_offset(self.text, character.textPosition + length))
    }

    /// The place of the caret before the character at `position`; its width is 0.
    ///
    /// # Errors
    /// Fails when `DirectWrite` cannot lay out the text.
    pub fn caret(&self, position: usize) -> Result<Rect> {
        let (mut x, mut y) = (0.0, 0.0);
        let mut character = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the three results outlive the call, which only writes to them.
        unsafe {
            self.layout.HitTestTextPosition(
                utf16_offset(self.text, position),
                false,
                &raw mut x,
                &raw mut y,
                &raw mut character,
            )
        }?;
        Ok(Rect::new(
            self.origin.0 + x,
            self.origin.1 + y,
            0.0,
            character.height,
        ))
    }

    /// The areas behind a selected range, one or more per line.
    ///
    /// # Errors
    /// Fails when `DirectWrite` cannot lay out the text.
    pub fn selection(&self, range: Range<usize>) -> Result<Vec<Rect>> {
        let start = utf16_offset(self.text, range.start);
        let length = utf16_offset(self.text, range.end).saturating_sub(start);
        if length == 0 {
            return Ok(Vec::new());
        }
        let (x, y) = self.origin;
        let mut count = 0;
        // SAFETY: `count` outlives the call. Without a buffer the call fails, but tells the size.
        let _too_small = unsafe {
            self.layout
                .HitTestTextRange(start, length, x, y, None, &raw mut count)
        };
        let size = usize::try_from(count).unwrap_or(0);
        let mut areas = vec![DWRITE_HIT_TEST_METRICS::default(); size];
        // SAFETY: the buffer and `count` outlive the call, which receives the length of the buffer.
        unsafe {
            self.layout
                .HitTestTextRange(start, length, x, y, Some(&mut areas), &raw mut count)
        }?;
        Ok(areas
            .iter()
            .map(|area| Rect::new(area.left, area.top, area.width, area.height))
            .collect())
    }
}

/// `DirectWrite` counts in UTF-16 units.
fn utf16_offset(text: &str, position: usize) -> u32 {
    let units = text
        .char_indices()
        .take_while(|(start, _)| *start < position)
        .map(|(_, character)| character.len_utf16())
        .sum::<usize>();
    u32::try_from(units).unwrap_or(u32::MAX)
}

/// The start of the character that holds a UTF-16 unit, or the end of the text.
fn byte_offset(text: &str, units: u32) -> usize {
    let mut left = usize::try_from(units).unwrap_or(usize::MAX);
    for (start, character) in text.char_indices() {
        if left < character.len_utf16() {
            return start;
        }
        left -= character.len_utf16();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{Align, Color, Flow, Font, Painter, TextStyle, Weight};

    #[test]
    fn offsets_agree_outside_the_first_plane() {
        let text = "a😀é";
        for (bytes, units) in [(0, 0), (1, 1), (5, 3), (7, 4)] {
            assert_eq!(utf16_offset(text, bytes), units);
            assert_eq!(byte_offset(text, units), bytes);
        }
        // The second half of a pair belongs to the same character.
        assert_eq!(byte_offset(text, 2), 1);
        assert_eq!(byte_offset(text, 99), text.len());
    }

    #[test]
    fn a_click_on_the_caret_finds_its_position() -> std::result::Result<(), crate::Error> {
        let style = TextStyle {
            font: Font::Text,
            size: 14.0,
            weight: Weight::Regular,
            align: Align::Left,
            color: Color::WHITE,
            flow: Flow::Paragraph,
        };
        let text = "one two three four";
        Painter::new()?.render(80, 200, 1.0, |canvas| {
            let map = canvas.text_map(text, Rect::new(5.0, 7.0, 60.0, 180.0), &style)?;
            for position in [0, 2, 9, text.len()] {
                let caret = map.caret(position)?;
                let middle = caret.y + caret.height / 2.0;
                assert_eq!(map.position_at(caret.x + 0.1, middle)?, position);
            }
            assert!(map.selection(0..text.len())?.len() > 1);
            assert_eq!(map.selection(3..3)?, []);
            Ok(())
        })?;
        Ok(())
    }
}
