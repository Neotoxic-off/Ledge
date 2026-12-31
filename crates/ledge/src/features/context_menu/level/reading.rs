//! A menu for screen readers.

use ledge_win::{
    automation::{Frame, Node, NodeId, Role, Tree},
    canvas::Heard,
    explorer::EntryState,
};

use super::{Level, Means};
use crate::{
    features::context_menu::rows::{Act, Entry, Row},
    ui::{Control, Place, control_ids, tree},
};

impl Level {
    pub(super) fn publish(&mut self, controls: &[Control<usize>], heard: &Heard) {
        let focus = self.selected.filter(|_| self.means == Means::Keyboard);
        let place = Place::whole(self.surface.scale());
        let mut tree = tree(Frame::Menu, controls, focus, heard, place);
        self.ids = control_ids(controls);
        describe(&mut tree, &self.rows, &self.ids);
        self.surface.publish(tree);
    }

    /// The row that a client designates, when it can be chosen.
    pub fn row_with_id(&self, id: NodeId) -> Option<usize> {
        let row = self.ids.iter().position(|known| *known == id)?;
        self.act(row).map(|_| row)
    }

    pub const fn draw_again(&mut self) {
        self.is_stale = true;
    }
}

/// Leaves the lines between the rows out, and says what each row is.
fn describe(tree: &mut Tree, rows: &[Row], ids: &[NodeId]) {
    tree.nodes.retain_mut(|node| {
        let row = ids.iter().position(|id| *id == node.id);
        match row.and_then(|index| rows.get(index)) {
            Some(Row::Entry(entry)) => {
                describe_entry(node, entry);
                true
            }
            Some(Row::Separator) => false,
            None => true,
        }
    });
}

fn describe_entry(node: &mut Node, entry: &Entry) {
    node.role = Role::MenuItem;
    node.is_enabled = entry.state != EntryState::Disabled;
    if entry.state == EntryState::Checked {
        node.name.push_str(", checked");
    }
    if matches!(entry.act, Act::Open(_)) {
        node.name.push_str(", submenu");
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::surface::Bounds;

    use super::*;
    use crate::features::context_menu::{
        label::Label,
        rows::{Picture, Submenu},
    };

    fn described(state: EntryState, act: Act) -> Node {
        let entry = Entry {
            label: Label::parse("View"),
            picture: Picture::None,
            state,
            act,
        };
        let mut node = Node {
            id: NodeId(1),
            name: "View".to_owned(),
            role: Role::Button,
            area: Bounds::default(),
            is_enabled: true,
        };
        describe_entry(&mut node, &entry);
        node
    }

    #[test]
    fn a_row_says_its_state_and_its_submenu() {
        let open = described(EntryState::Enabled, Act::Open(Submenu::Layouts));
        assert_eq!(
            (open.name.as_str(), open.is_enabled),
            ("View, submenu", true)
        );
        let checked = described(EntryState::Checked, Act::ShowOriginal);
        assert_eq!(checked.name, "View, checked");
        assert!(!described(EntryState::Disabled, Act::ShowOriginal).is_enabled);
    }
}
