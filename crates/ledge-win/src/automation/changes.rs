//! What changed between two drawings, and how clients are told.

use std::{ptr, sync::Arc};

use windows::Win32::{
    System::Variant::VARIANT,
    UI::Accessibility::{
        IRawElementProviderSimple, StructureChangeType_ChildrenInvalidated, ToggleState_Off,
        ToggleState_On, UIA_AutomationFocusChangedEventId, UIA_EVENT_ID, UIA_NamePropertyId,
        UIA_PROPERTY_ID, UIA_RangeValueValuePropertyId, UIA_SelectionItem_ElementSelectedEventId,
        UIA_ToggleToggleStatePropertyId, UIA_ValueValuePropertyId, UiaRaiseAutomationEvent,
        UiaRaiseAutomationPropertyChangedEvent, UiaRaiseStructureChangedEvent,
    },
};

use super::{
    announce,
    node::{FieldText, Node, NodeId, Role, Tree},
    patterns::to_percent,
    provider::NodeProvider,
    served::Served,
};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Change {
    /// Nodes came, left or moved to another place in the order.
    Structure,
    Renamed(NodeId, String),
    Toggled(NodeId, bool),
    Slid(NodeId, f32),
    Selected(NodeId),
    Typed(NodeId, String),
    Focus(NodeId),
    Alert(String),
}

pub(super) fn changes(old: &Tree, new: &Tree) -> Vec<Change> {
    let mut found = Vec::new();
    let ids = |tree: &Tree| tree.nodes.iter().map(|node| node.id).collect::<Vec<_>>();
    if ids(old) != ids(new) {
        found.push(Change::Structure);
    }
    for node in &new.nodes {
        let Some(before) = old.node(node.id) else {
            continue;
        };
        if before.name != node.name {
            found.push(Change::Renamed(node.id, node.name.clone()));
        }
        found.extend(value_change(before, node));
    }
    if old.focus != new.focus {
        found.extend(new.focus.map(Change::Focus));
    }
    if old.alert != new.alert {
        found.extend(new.alert.clone().map(Change::Alert));
    }
    found
}

fn value_change(before: &Node, node: &Node) -> Option<Change> {
    if before.role == node.role {
        return None;
    }
    match &node.role {
        Role::Toggle { is_on } => Some(Change::Toggled(node.id, *is_on)),
        Role::Slider { value, .. } => Some(Change::Slid(node.id, *value)),
        Role::Choice { is_selected: true } => Some(Change::Selected(node.id)),
        Role::Field(FieldText::Line(text) | FieldText::Paragraphs(text)) => {
            Some(Change::Typed(node.id, text.clone()))
        }
        _ => None,
    }
}

impl Change {
    /// Tells the clients. One that misses an event still reads the new nodes.
    pub(super) fn raise(&self, served: &Arc<Served>, root: &IRawElementProviderSimple) {
        let tell = |id: NodeId, property, value: VARIANT| {
            raise_property(&NodeProvider::simple(served, id), property, &value);
        };
        let raise = |id: NodeId, event| raise_event(&NodeProvider::simple(served, id), event);
        match self {
            Self::Structure => raise_structure(root),
            Self::Renamed(id, name) => tell(*id, UIA_NamePropertyId, name.as_str().into()),
            Self::Toggled(id, is_on) => {
                let state = if *is_on {
                    ToggleState_On
                } else {
                    ToggleState_Off
                };
                tell(*id, UIA_ToggleToggleStatePropertyId, state.0.into());
            }
            Self::Slid(id, value) => {
                tell(
                    *id,
                    UIA_RangeValueValuePropertyId,
                    to_percent(*value).into(),
                );
            }
            Self::Typed(id, text) => tell(*id, UIA_ValueValuePropertyId, text.as_str().into()),
            Self::Selected(id) => raise(*id, UIA_SelectionItem_ElementSelectedEventId),
            Self::Focus(id) => raise(*id, UIA_AutomationFocusChangedEventId),
            Self::Alert(text) => announce(root, text),
        }
    }
}

fn raise_structure(root: &IRawElementProviderSimple) {
    let change = StructureChangeType_ChildrenInvalidated;
    // SAFETY: the provider is live; this kind of change names no node.
    let _told = unsafe { UiaRaiseStructureChangedEvent(root, change, ptr::null_mut(), 0) };
}

fn raise_event(node: &IRawElementProviderSimple, event: UIA_EVENT_ID) {
    // SAFETY: the provider is live.
    let _told = unsafe { UiaRaiseAutomationEvent(node, event) };
}

/// The old value is optional: Windows documents an empty one.
fn raise_property(node: &IRawElementProviderSimple, property: UIA_PROPERTY_ID, value: &VARIANT) {
    // SAFETY: the provider is live and both values outlive the call.
    let _told = unsafe {
        UiaRaiseAutomationPropertyChangedEvent(node, property, &VARIANT::default(), value)
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{automation::Frame, surface::Bounds};

    const FIRST: NodeId = NodeId(1);
    const SECOND: NodeId = NodeId(2);

    fn tree(roles: &[(NodeId, Role)]) -> Tree {
        Tree {
            frame: Frame::Dialog,
            nodes: roles
                .iter()
                .map(|(id, role)| Node {
                    id: *id,
                    name: String::new(),
                    role: role.clone(),
                    area: Bounds::default(),
                    is_enabled: true,
                })
                .collect(),
            focus: None,
            alert: None,
        }
    }

    #[test]
    fn a_new_value_is_not_a_new_structure() {
        let old = tree(&[(FIRST, Role::Toggle { is_on: false })]);
        let new = tree(&[(FIRST, Role::Toggle { is_on: true })]);
        assert_eq!(changes(&old, &new), [Change::Toggled(FIRST, true)]);
        assert_eq!(changes(&new, &new), []);
    }

    #[test]
    fn an_order_change_and_a_focus_change_are_told() {
        let old = tree(&[(FIRST, Role::Button), (SECOND, Role::Button)]);
        let new = Tree {
            focus: Some(SECOND),
            alert: Some("No network".to_owned()),
            ..tree(&[(SECOND, Role::Button), (FIRST, Role::Button)])
        };
        assert_eq!(
            changes(&old, &new),
            [
                Change::Structure,
                Change::Focus(SECOND),
                Change::Alert("No network".to_owned())
            ]
        );
    }

    #[test]
    fn a_masked_text_is_never_told() {
        let line = Role::Field(FieldText::Line("abc".to_owned()));
        let old = tree(&[(FIRST, line)]);
        let new = tree(&[(FIRST, Role::Field(FieldText::Masked))]);
        assert_eq!(changes(&old, &new), []);
    }
}
