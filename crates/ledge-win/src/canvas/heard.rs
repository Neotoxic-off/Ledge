//! The texts of a drawing, for the clients that read the screen aloud.

use std::cell::RefCell;

use super::{Canvas, Font, Rect};
use crate::Result;

/// A text and the visible part of its area, with the origin of the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct HeardText {
    pub text: String,
    pub area: Rect,
}

/// What a drawing says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    pub texts: Vec<HeardText>,
    /// What the user must know now.
    pub alert: Option<String>,
}

impl Canvas<'_> {
    /// Remembers the texts drawn from now on.
    pub(crate) fn listen(&mut self) {
        self.heard = Some(RefCell::default());
    }

    #[must_use]
    pub const fn is_heard(&self) -> bool {
        self.heard.is_some()
    }

    /// Marks a text as what the user must know now, whether it is drawn or not.
    pub fn alert(&self, text: &str) {
        if let Some(heard) = &self.heard
            && !text.is_empty()
        {
            heard.borrow_mut().alert = Some(text.to_owned());
        }
    }

    /// Takes the texts drawn since the last call. `None` while nobody reads the surface.
    #[must_use]
    pub fn take_heard(&self) -> Option<Heard> {
        self.heard.as_ref().map(RefCell::take)
    }

    /// Draws what other programs must not read, such as a login code: they get `spoken` instead.
    ///
    /// # Errors
    /// Fails when `draw` fails.
    pub fn spoken_as(
        &self,
        spoken: &str,
        area: Rect,
        draw: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let first = self.heard_count();
        let drawn = draw();
        if let Some(heard) = &self.heard {
            heard.borrow_mut().texts.truncate(first);
        }
        self.hear(spoken, area, Font::Text);
        drawn
    }

    /// An icon is a letter that means nothing when it is read.
    pub(super) fn hear(&self, text: &str, area: Rect, font: Font) {
        if let Some(heard) = &self.heard
            && font != Font::Icon
            && !text.trim().is_empty()
        {
            heard.borrow_mut().texts.push(HeardText {
                text: text.to_owned(),
                area,
            });
        }
    }

    pub(super) fn heard_count(&self) -> usize {
        self.heard
            .as_ref()
            .map_or(0, |heard| heard.borrow().texts.len())
    }

    /// Cuts the texts heard since `first` to a visible area, and forgets those outside of it.
    pub(super) fn clip_heard(&self, first: usize, visible: Rect) {
        let Some(heard) = &self.heard else {
            return;
        };
        let texts = &mut heard.borrow_mut().texts;
        let inside = texts.split_off(first.min(texts.len()));
        texts.extend(inside.into_iter().filter_map(|text| {
            let area = common_part(text.area, visible)?;
            Some(HeardText { area, ..text })
        }));
    }
}

fn common_part(one: Rect, other: Rect) -> Option<Rect> {
    let (left, top) = (one.x.max(other.x), one.y.max(other.y));
    let width = one.right().min(other.right()) - left;
    let height = one.bottom().min(other.bottom()) - top;
    (width > 0.0 && height > 0.0).then(|| Rect::new(left, top, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_scrolled_out_of_sight_is_not_read() {
        let list = Rect::new(0.0, 10.0, 100.0, 50.0);
        let half = common_part(Rect::new(0.0, 0.0, 100.0, 20.0), list);
        assert_eq!(half, Some(Rect::new(0.0, 10.0, 100.0, 10.0)));
        assert_eq!(common_part(Rect::new(0.0, 60.0, 100.0, 20.0), list), None);
    }
}
