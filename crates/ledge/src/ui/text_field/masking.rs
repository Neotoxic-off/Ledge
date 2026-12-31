//! A field that hides what is typed: one bullet for each character.

use std::borrow::Cow;

use ledge_win::automation::FieldText;

use super::{Shape, TextField};

const BULLET: &str = "\u{2022}";

/// What the field shows of its text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Secrecy {
    #[default]
    Visible,
    /// Bullets are drawn. The text is never copied, and is not kept in the history.
    Masked,
}

impl TextField {
    /// An empty field that hides what is typed.
    pub fn masked() -> Self {
        Self {
            secrecy: Secrecy::Masked,
            ..Self::default()
        }
    }

    /// The text for a screen reader, which never gets a hidden one.
    pub fn spoken(&self) -> FieldText {
        match (self.secrecy, self.shape) {
            (Secrecy::Masked, _) => FieldText::Masked,
            (Secrecy::Visible, Shape::Line) => FieldText::Line(self.text.clone()),
            (Secrecy::Visible, Shape::Paragraphs) => FieldText::Paragraphs(self.text.clone()),
        }
    }

    /// The text as it is drawn.
    pub fn shown(&self) -> Cow<'_, str> {
        match self.secrecy {
            Secrecy::Visible => Cow::Borrowed(&self.text),
            Secrecy::Masked => Cow::Owned(BULLET.repeat(self.text.chars().count())),
        }
    }

    /// The place in the drawn text of a position in the text.
    pub fn to_shown(&self, position: usize) -> usize {
        match self.secrecy {
            Secrecy::Visible => position,
            Secrecy::Masked => self.text[..position].chars().count() * BULLET.len(),
        }
    }

    /// The position in the text of a place in the drawn text.
    pub fn position_of(&self, place: usize) -> usize {
        match self.secrecy {
            Secrecy::Visible => place,
            Secrecy::Masked => self
                .text
                .char_indices()
                .nth(place / BULLET.len())
                .map_or(self.text.len(), |(position, _)| position),
        }
    }
}
