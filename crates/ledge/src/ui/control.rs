//! The controls of a view: where they are, what they are called and what they do.
//!
//! A view is redrawn as a whole. While drawing, each control records itself; the pointer, the
//! keyboard and screen readers all use that list.

use ledge_win::{automation::FieldText, canvas::Rect, surface::KeyPress};

use super::Point;

/// What a control is, for screen readers and for the way it reacts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Role {
    Button,
    /// A choice among several rows or tabs.
    Choice {
        is_selected: bool,
    },
    Toggle {
        is_on: bool,
    },
    /// From 0 to 1.
    Slider {
        value: f32,
    },
    TextField,
}

/// The place, the accessible name and the action of a control about to be drawn.
#[derive(Debug, Clone, Copy)]
pub struct Slot<'name, A> {
    pub area: Rect,
    pub name: &'name str,
    pub action: A,
}

/// A control as it was last drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Control<A> {
    pub area: Rect,
    pub name: String,
    pub role: Role,
    /// The content of a field, or the value of a slider in words, when a screen reader listens.
    pub text: Option<FieldText>,
    pub action: A,
}

/// How the user used a control.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// A left click, Enter or Space.
    Click,
    MiddleClick,
    RightClick,
    /// A slider was put at this value, from 0 to 1.
    Slide(f32),
    /// The wheel turned over the control, or an arrow key moved a slider: positive is up.
    Step(f32),
    /// A text field got the pointer, at a position measured from its top left corner.
    PlaceCaret(Point),
    /// The pointer moved with the button down, in a text field.
    ExtendSelection(Point),
    Type(char),
    /// A key that a text field handles: arrows, deletion, copy and paste.
    Edit(KeyPress),
}

/// What the pointer and the keyboard designate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Attention {
    pub pointer: Option<Point>,
    /// Index of the control that has the keyboard.
    pub focus: Option<usize>,
    /// The focus mark is drawn only once the user has used the keyboard.
    pub shows_focus: bool,
}

/// The index of the control under a point; the last one drawn is on top.
pub fn control_at<A>(controls: &[Control<A>], point: Point) -> Option<usize> {
    controls
        .iter()
        .rposition(|control| point.is_in(control.area))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(area: Rect) -> Control<()> {
        Control {
            area,
            name: String::new(),
            role: Role::Button,
            text: None,
            action: (),
        }
    }

    #[test]
    fn control_at_prefers_the_last_one_drawn() {
        let controls = [
            control(Rect::new(0.0, 0.0, 100.0, 100.0)),
            control(Rect::new(10.0, 10.0, 10.0, 10.0)),
        ];
        let at = |x, y| control_at(&controls, Point { x, y });
        assert_eq!(at(15.0, 15.0), Some(1));
        assert_eq!(at(50.0, 50.0), Some(0));
        assert_eq!(at(100.0, 50.0), None);
    }
}
