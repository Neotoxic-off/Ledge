//! What screen readers get of a drawing: its controls, then the texts that belong to none.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use ledge_win::{
    automation::{self, FieldText, Frame, Node, NodeId, Tree},
    canvas::{Heard, HeardText, Rect},
    surface::Bounds,
};

use super::{Control, Point, Role, control_at};
use crate::bar::to_pixels;

/// A text may stick out of its control by this much.
const TOLERANCE: f32 = 1.0;
/// The words that a toggle already says by its state.
const STATE_WORDS: [&str; 2] = ["On", "Off"];

/// Where the origin of a view is in its surface.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub scale: f32,
}

impl Place {
    /// A view that fills its surface.
    pub const fn whole(scale: f32) -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            scale,
        }
    }
}

/// Gives the same number to the same control as long as its name and its rank among the controls
/// of that name stay the same.
#[derive(Default)]
struct Numbers {
    given: HashMap<(u8, String), u32>,
}

impl Numbers {
    fn next(&mut self, kind: u8, name: &str) -> NodeId {
        let rank = self.given.entry((kind, name.to_owned())).or_default();
        *rank += 1;
        let mut hasher = DefaultHasher::new();
        (kind, name, *rank).hash(&mut hasher);
        let [a, b, c, d, ..] = hasher.finish().to_ne_bytes();
        NodeId(u32::from_ne_bytes([a, b, c, d]))
    }
}

const fn kind_of(role: Role) -> u8 {
    match role {
        Role::Button => 1,
        Role::Choice { .. } => 2,
        Role::Toggle { .. } => 3,
        Role::Slider { .. } => 4,
        Role::TextField => 5,
    }
}

/// The numbers of the controls, in their order.
pub fn control_ids<A>(controls: &[Control<A>]) -> Vec<NodeId> {
    let mut numbers = Numbers::default();
    number_controls(controls, &mut numbers)
}

/// The control that a client designates, when it is still there.
pub fn control_with_id<A>(controls: &[Control<A>], id: NodeId) -> Option<usize> {
    control_ids(controls).iter().position(|known| *known == id)
}

/// Everything that clients read of a surface. `focus` is the control that has the keyboard.
pub fn tree<A>(
    frame: Frame,
    controls: &[Control<A>],
    focus: Option<usize>,
    heard: &Heard,
    place: Place,
) -> Tree {
    Tree {
        frame,
        nodes: nodes(controls, heard, place),
        focus: focus.and_then(|index| control_ids(controls).get(index).copied()),
        alert: heard.alert.clone(),
    }
}

/// The nodes in reading order.
fn nodes<A>(controls: &[Control<A>], heard: &Heard, place: Place) -> Vec<Node> {
    let mut numbers = Numbers::default();
    let ids = number_controls(controls, &mut numbers);
    let mut names: Vec<String> = controls.iter().map(|one| one.name.clone()).collect();
    let mut loose: Vec<&HeardText> = Vec::new();
    for heard_text in &heard.texts {
        match owner(controls, heard_text.area) {
            Some(index) => complete(&mut names[index], &controls[index], &heard_text.text),
            None => loose.push(heard_text),
        }
    }
    let mut nodes: Vec<Node> = controls
        .iter()
        .zip(ids)
        .zip(names)
        .map(|((control, id), name)| Node {
            id,
            name,
            role: role_of(control),
            area: pixels(control.area, place),
            is_enabled: true,
        })
        .collect();
    for text in loose {
        insert_text(&mut nodes, text, &mut numbers, place);
    }
    nodes
}

fn number_controls<A>(controls: &[Control<A>], numbers: &mut Numbers) -> Vec<NodeId> {
    controls
        .iter()
        .map(|control| numbers.next(kind_of(control.role), &control.name))
        .collect()
}

/// The control that a text is written on.
fn owner<A>(controls: &[Control<A>], text: Rect) -> Option<usize> {
    let centre = Point {
        x: text.x + text.width / 2.0,
        y: text.y + text.height / 2.0,
    };
    control_at(controls, centre).filter(|&index| {
        let area = controls[index].area;
        text.y >= area.y - TOLERANCE && text.bottom() <= area.bottom() + TOLERANCE
    })
}

/// Adds to a name what its control shows and that is not said elsewhere.
fn complete<A>(name: &mut String, control: &Control<A>, text: &str) {
    let is_value = match &control.text {
        Some(FieldText::Line(value) | FieldText::Paragraphs(value)) => value.contains(text),
        Some(FieldText::Masked) | None => false,
    };
    let is_state = matches!(control.role, Role::Toggle { .. }) && STATE_WORDS.contains(&text);
    // A mark such as "!" says nothing more than the name does.
    let is_mark = !text.contains(char::is_alphanumeric);
    if !is_value && !is_state && !is_mark && !name.contains(text) {
        name.push_str(", ");
        name.push_str(text);
    }
}

fn role_of<A>(control: &Control<A>) -> automation::Role {
    let text = control.text.clone();
    match control.role {
        Role::Button => automation::Role::Button,
        Role::Choice { is_selected } => automation::Role::Choice { is_selected },
        Role::Toggle { is_on } => automation::Role::Toggle { is_on },
        Role::Slider { value } => automation::Role::Slider {
            value,
            words: match text {
                Some(FieldText::Line(words)) => words,
                _ => String::new(),
            },
        },
        // A field that says nothing of its text is read as a hidden one.
        Role::TextField => automation::Role::Field(text.unwrap_or(FieldText::Masked)),
    }
}

/// Puts a text before the first node that is lower, or further on the same line.
fn insert_text(nodes: &mut Vec<Node>, heard: &HeardText, numbers: &mut Numbers, place: Place) {
    let area = pixels(heard.area, place);
    let index = nodes
        .iter()
        .position(|node| (node.area.y, node.area.x) > (area.y, area.x))
        .unwrap_or(nodes.len());
    let node = Node {
        id: numbers.next(0, &heard.text),
        name: heard.text.clone(),
        role: automation::Role::Text,
        area,
        is_enabled: true,
    };
    nodes.insert(index, node);
}

/// The place of an area of the view in the surface, in real pixels.
fn pixels(area: Rect, place: Place) -> Bounds {
    let length = |value: f32| to_pixels(value.max(0.0), place.scale);
    Bounds {
        x: length(area.x + place.left).cast_signed(),
        y: length(area.y + place.top).cast_signed(),
        width: length(area.width),
        height: length(area.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place {
        left: 8.0,
        top: 8.0,
        scale: 1.0,
    };

    fn control(name: &str, y: f32, role: Role) -> Control<()> {
        Control {
            area: Rect::new(0.0, y, 100.0, 40.0),
            name: name.to_owned(),
            role,
            text: None,
            action: (),
        }
    }

    fn heard(texts: &[(&str, f32)]) -> Heard {
        Heard {
            texts: texts
                .iter()
                .map(|(text, y)| HeardText {
                    text: (*text).to_owned(),
                    area: Rect::new(10.0, *y, 50.0, 20.0),
                })
                .collect(),
            alert: None,
        }
    }

    fn names(nodes: &[Node]) -> Vec<&str> {
        nodes.iter().map(|node| node.name.as_str()).collect()
    }

    #[test]
    fn a_text_on_a_control_completes_its_name() {
        let controls = [control("Ada", 0.0, Role::Button)];
        let nodes = nodes(&controls, &heard(&[("Ada", 0.0), ("Lunch?", 20.0)]), PLACE);
        assert_eq!(names(&nodes), ["Ada, Lunch?"]);
    }

    #[test]
    fn other_texts_are_read_at_their_place() {
        let controls = [
            control("One", 50.0, Role::Button),
            control("Two", 150.0, Role::Button),
        ];
        let heard = heard(&[("Title", 0.0), ("Between", 110.0), ("End", 200.0)]);
        let nodes = nodes(&controls, &heard, PLACE);
        assert_eq!(names(&nodes), ["Title", "One", "Between", "Two", "End"]);
        assert_eq!(nodes[1].area.y, 58);
    }

    #[test]
    fn a_control_keeps_its_number_when_another_one_comes_before() {
        let first = [control("Mail", 0.0, Role::Button)];
        let later = [
            control("Clock", 0.0, Role::Button),
            control("Mail", 50.0, Role::Button),
        ];
        let id = control_ids(&first)[0];
        assert_eq!(control_with_id(&later, id), Some(1));
        assert_eq!(control_with_id(&later[..1], id), None);
    }

    #[test]
    fn two_controls_of_the_same_name_have_their_own_number() {
        let twice = [
            control("Delete", 0.0, Role::Button),
            control("Delete", 50.0, Role::Button),
        ];
        let ids = control_ids(&twice);
        assert_ne!(ids[0], ids[1]);
    }

    #[test]
    fn a_state_word_and_a_field_without_text_stay_silent() {
        let controls = [
            control("Wi-Fi", 0.0, Role::Toggle { is_on: true }),
            control("Password", 50.0, Role::TextField),
        ];
        let nodes = nodes(&controls, &heard(&[("On", 10.0), ("!", 10.0)]), PLACE);
        assert_eq!(names(&nodes), ["Wi-Fi", "Password"]);
        assert_eq!(nodes[1].role, automation::Role::Field(FieldText::Masked));
    }
}
