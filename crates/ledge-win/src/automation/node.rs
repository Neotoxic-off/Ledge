//! What clients read of a surface.

use crate::surface::Bounds;

/// The same control keeps its number from one drawing to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

/// The text of a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldText {
    Line(String),
    Paragraphs(String),
    /// Clients learn that the text is hidden, and never read it.
    Masked,
}

/// What a node is, with its value.
#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    Text,
    Button,
    MenuItem,
    /// One of several rows or tabs.
    Choice {
        is_selected: bool,
    },
    Toggle {
        is_on: bool,
    },
    Slider {
        /// From 0 to 1.
        value: f32,
        /// The value as it is shown.
        words: String,
    },
    Field(FieldText),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    pub role: Role,
    /// In real pixels from the top left of the surface. Without a height it is out of sight.
    pub area: Bounds,
    pub is_enabled: bool,
}

/// What the surface itself is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Dialog,
    Bar,
    Menu,
    List,
    Notice,
}

/// The nodes of a surface, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub frame: Frame,
    pub nodes: Vec<Node>,
    /// The node that has the keyboard.
    pub focus: Option<NodeId>,
    /// What went wrong, or what the user must know now. A new one is said aloud.
    pub alert: Option<String>,
}

impl Tree {
    pub(super) const fn empty() -> Self {
        Self {
            frame: Frame::Notice,
            nodes: Vec::new(),
            focus: None,
            alert: None,
        }
    }

    pub(super) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The last node drawn at a point of the surface is on top.
    pub(super) fn node_at(&self, x: f64, y: f64) -> Option<&Node> {
        let is_within = |at: f64, start: i32, length: u32| {
            let distance = at - f64::from(start);
            (0.0..f64::from(length)).contains(&distance)
        };
        self.nodes.iter().rev().find(|node| {
            let area = node.area;
            is_within(x, area.x, area.width) && is_within(y, area.y, area.height)
        })
    }

    /// The node just before or just after another one.
    pub(super) fn neighbour(&self, id: NodeId, step: isize) -> Option<&Node> {
        let place = self.nodes.iter().position(|node| node.id == id)?;
        self.nodes.get(place.checked_add_signed(step)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let node = |id, y| Node {
            id: NodeId(id),
            name: String::new(),
            role: Role::Button,
            area: Bounds {
                x: 10,
                y,
                width: 20,
                height: 20,
            },
            is_enabled: true,
        };
        Tree {
            nodes: vec![node(1, 0), node(2, 10)],
            ..Tree::empty()
        }
    }

    #[test]
    fn the_last_node_drawn_is_on_top() {
        let tree = tree();
        let at = |x, y| tree.node_at(x, y).map(|node| node.id.0);
        assert_eq!((at(10.0, 5.0), at(10.0, 15.0)), (Some(1), Some(2)));
        assert_eq!((at(30.0, 5.0), at(9.5, 5.0)), (None, None));
    }

    #[test]
    fn neighbours_stop_at_both_ends() {
        let tree = tree();
        let from = |id, step| tree.neighbour(NodeId(id), step).map(|node| node.id.0);
        assert_eq!((from(1, 1), from(1, -1)), (Some(2), None));
        assert_eq!((from(2, 1), from(3, 1)), (None, None));
    }
}
