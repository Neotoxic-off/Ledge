//! The text typed in a field or in an editor, with its caret, its selection and its history.

mod masking;
#[cfg(test)]
mod tests;
mod words;

use std::{mem, ops::Range};

use ledge_win::{
    clipboard,
    surface::{Key, KeyPress},
};

use super::{Gesture, Point};
use masking::Secrecy;
use words::{next_word, previous_word};

const MAX_UNDO: usize = 100;
const MAX_PASTED: usize = 100_000;
/// Enough for any address, password or message on one line.
const MAX_LINE: usize = 2000;
const PAGE: f32 = 12.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Shape {
    #[default]
    Line,
    Paragraphs,
}

/// What a caret move does to the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Move,
    Extend,
}

impl Reach {
    const fn of(press: KeyPress) -> Self {
        if press.has_shift {
            Self::Extend
        } else {
            Self::Move
        }
    }
}

/// A place that only the next drawing can turn into a position in the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// From the top left corner of the control.
    Point(Point),
    /// So many lines lower, or higher when negative.
    Lines(f32),
}

#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    text: String,
    caret: usize,
    anchor: usize,
}

/// Text being typed, on one line or on several.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextField {
    text: String,
    /// Always between two characters, like `anchor`.
    caret: usize,
    /// The other end of the selection; the same as the caret when nothing is selected.
    anchor: usize,
    shape: Shape,
    secrecy: Secrecy,
    targets: Vec<(Target, Reach)>,
    history: Vec<Snapshot>,
    /// Where the last typed character ended: the next one joins the same step of the history.
    typed_until: Option<usize>,
    /// The column that Up and Down try to keep.
    column: Option<f32>,
    /// How far a line longer than its field is scrolled.
    offset: f32,
    has_moved: bool,
}

impl TextField {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            caret: text.len(),
            anchor: text.len(),
            ..Self::default()
        }
    }

    /// Several lines, with the caret at the start.
    pub fn paragraphs(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            shape: Shape::Paragraphs,
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub const fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn clear(&mut self) {
        *self = Self {
            shape: self.shape,
            secrecy: self.secrecy,
            ..Self::default()
        };
    }

    /// Replaces the whole text as one step that can be undone. The caret stays where it was.
    pub fn replace_text(&mut self, text: String) {
        self.remember();
        self.text = text;
        self.put_caret(self.caret, Reach::Move);
    }

    /// Types a text at the caret, over the selection.
    pub fn insert(&mut self, text: &str) {
        self.remember();
        self.replace_selection(text);
    }

    /// The places that wait for this drawing.
    pub fn take_targets(&mut self) -> Vec<(Target, Reach)> {
        mem::take(&mut self.targets)
    }

    /// True once after the caret moved, so that the drawing scrolls to it.
    pub const fn take_moved(&mut self) -> bool {
        mem::replace(&mut self.has_moved, false)
    }

    /// Puts the caret at a byte position, or just before the character that contains it.
    pub fn put_caret(&mut self, position: usize, reach: Reach) {
        self.caret = self.text.floor_char_boundary(position);
        if reach == Reach::Move {
            self.anchor = self.caret;
        }
        self.typed_until = None;
        self.column = None;
        self.has_moved = true;
    }

    /// The column to keep while the caret goes up or down from `x`.
    pub fn keep_column(&mut self, x: f32) -> f32 {
        *self.column.get_or_insert(x)
    }

    /// Goes to a position found from the kept column.
    pub fn put_caret_in_column(&mut self, position: usize, reach: Reach) {
        let column = self.column;
        self.put_caret(position, reach);
        self.column = column;
    }

    /// Scrolls a line so that its caret at `x` is in a field of this width; returns how far.
    pub fn scroll_line(&mut self, x: f32, width: f32) -> f32 {
        self.offset = self.offset.clamp((x - width).max(0.0), x.max(0.0));
        self.offset
    }

    pub const fn offset(&self) -> f32 {
        self.offset
    }

    /// Applies what the user did to the field. Returns true when it must be drawn again.
    pub fn apply(&mut self, gesture: Gesture) -> bool {
        match gesture {
            Gesture::Type(character) => self.type_character(character),
            Gesture::PlaceCaret(point) => self.targets.push((Target::Point(point), Reach::Move)),
            Gesture::ExtendSelection(point) => {
                self.targets.push((Target::Point(point), Reach::Extend));
            }
            Gesture::Edit(press) => return self.edit(press),
            _ => return false,
        }
        true
    }

    fn type_character(&mut self, character: char) {
        let continues = self.typed_until == Some(self.caret) && self.selection().is_empty();
        if !continues || character.is_whitespace() {
            self.remember();
        }
        self.replace_selection(character.encode_utf8(&mut [0; 4]));
        self.typed_until = Some(self.caret);
    }

    fn edit(&mut self, press: KeyPress) -> bool {
        if let Some(letter) = press.control_character() {
            return self.command(letter);
        }
        match press.key {
            Key::Backspace | Key::Delete => self.erase(press),
            Key::Enter if self.shape == Shape::Paragraphs => self.insert("\n"),
            _ => return self.travel(press),
        }
        true
    }

    fn command(&mut self, letter: char) -> bool {
        match letter {
            'A' => {
                self.put_caret(0, Reach::Move);
                self.put_caret(self.text.len(), Reach::Extend);
            }
            'C' => self.copy(),
            'X' => {
                self.copy();
                self.insert("");
            }
            'V' => self.paste(),
            'Z' => self.undo(),
            _ => return false,
        }
        true
    }

    fn travel(&mut self, press: KeyPress) -> bool {
        let reach = Reach::of(press);
        let selection = self.selection();
        let collapses = reach == Reach::Move && !selection.is_empty() && !press.has_control;
        let position = match press.key {
            Key::Left if collapses => selection.start,
            Key::Right if collapses => selection.end,
            Key::Left => self.before(press),
            Key::Right => self.after(press),
            Key::Home if press.has_control => 0,
            Key::End if press.has_control => self.text.len(),
            Key::Home => self.text[..self.caret].rfind('\n').map_or(0, |at| at + 1),
            Key::End => self.text[self.caret..]
                .find('\n')
                .map_or(self.text.len(), |at| self.caret + at),
            _ => return self.travel_lines(press.key, reach),
        };
        self.put_caret(position, reach);
        true
    }

    fn travel_lines(&mut self, key: Key, reach: Reach) -> bool {
        let lines = match key {
            Key::Up => -1.0,
            Key::Down => 1.0,
            Key::PageUp => -PAGE,
            Key::PageDown => PAGE,
            _ => return false,
        };
        if self.shape == Shape::Paragraphs {
            self.targets.push((Target::Lines(lines), reach));
        }
        self.shape == Shape::Paragraphs
    }

    fn erase(&mut self, press: KeyPress) {
        if self.selection().is_empty() {
            self.anchor = if press.key == Key::Backspace {
                self.before(press)
            } else {
                self.after(press)
            };
        }
        if !self.selection().is_empty() {
            self.insert("");
        }
    }

    /// One character before the caret, or one word with Control.
    fn before(&self, press: KeyPress) -> usize {
        if press.has_control {
            if self.secrecy == Secrecy::Masked {
                return 0;
            }
            return previous_word(&self.text, self.caret);
        }
        let last = self.text[..self.caret].chars().next_back();
        self.caret - last.map_or(0, char::len_utf8)
    }

    fn after(&self, press: KeyPress) -> usize {
        if press.has_control {
            if self.secrecy == Secrecy::Masked {
                return self.text.len();
            }
            return next_word(&self.text, self.caret);
        }
        let first = self.text[self.caret..].chars().next();
        self.caret + first.map_or(0, char::len_utf8)
    }

    fn copy(&self) {
        let selected = &self.text[self.selection()];
        if selected.is_empty() || self.secrecy == Secrecy::Masked {
            return;
        }
        if let Err(error) = clipboard::set_text(selected) {
            eprintln!("ledge: cannot copy: {error}");
        }
    }

    fn paste(&mut self) {
        match clipboard::text() {
            Ok(Some(text)) => self.insert(&pasted(&text, self.shape)),
            Ok(None) => {}
            Err(error) => eprintln!("ledge: cannot paste: {error}"),
        }
    }

    // shortcut: each step holds the whole text, store the changes when notes grow very large.
    fn remember(&mut self) {
        if self.secrecy == Secrecy::Masked {
            return;
        }
        if self.history.len() == MAX_UNDO {
            self.history.remove(0);
        }
        self.history.push(Snapshot {
            text: self.text.clone(),
            caret: self.caret,
            anchor: self.anchor,
        });
    }

    fn undo(&mut self) {
        if let Some(last) = self.history.pop() {
            self.text = last.text;
            self.put_caret(last.anchor, Reach::Move);
            self.put_caret(last.caret, Reach::Extend);
        }
    }

    fn replace_selection(&mut self, text: &str) {
        let selection = self.selection();
        let kept = self.text.chars().count() - self.text[selection.clone()].chars().count();
        let limit = match self.shape {
            Shape::Line => MAX_LINE.saturating_sub(kept),
            Shape::Paragraphs => usize::MAX,
        };
        let typed: String = text.chars().take(limit).collect();
        let end = selection.start + typed.len();
        self.text.replace_range(selection, &typed);
        self.put_caret(end, Reach::Move);
    }
}

/// What can enter a field: no control character, and no line break on a single line.
fn pasted(text: &str, shape: Shape) -> String {
    let (text, line_break) = match shape {
        Shape::Line => (text.trim(), ' '),
        Shape::Paragraphs => (text, '\n'),
    };
    text.replace("\r\n", "\n")
        .chars()
        .take(MAX_PASTED)
        .filter_map(|character| match character {
            '\n' => Some(line_break),
            '\t' => Some(' '),
            _ => Some(character).filter(|character| !character.is_control()),
        })
        .collect()
}
