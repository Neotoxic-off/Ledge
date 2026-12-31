//! A panel for screen readers: what they read of it, and what they ask of its controls.

use ledge_win::{
    automation::{Assist, Frame, Tree},
    canvas::Heard,
};

use super::{Hosted, Response, View};
use crate::{
    panel::to_single,
    ui::{Gesture, Place, Role, control_with_id, tree},
};

impl<V: View> Hosted<V> {
    pub(super) fn spoken(&self, heard: &Heard, place: Place) -> Tree {
        if self.shows_keys {
            return tree::<V::Action>(Frame::Dialog, &[], None, heard, place);
        }
        // Before the first Tab, only a text field shows that it has the keyboard.
        let is_shown =
            self.attention.shows_focus || self.role(self.attention.focus) == Some(Role::TextField);
        let focus = self.attention.focus.filter(|_| is_shown);
        tree(Frame::Dialog, &self.controls, focus, heard, place)
    }

    pub(super) fn assist(&mut self, assist: Assist) -> Response {
        let (id, gesture) = match assist {
            Assist::Listen => return Response::Redraw,
            Assist::Focus(id) => (id, None),
            Assist::Use(id) => (id, Some(Gesture::Click)),
            Assist::Set(id, value) => (id, Some(Gesture::Slide(to_single(value)))),
        };
        // The control may have left the panel since the client found it.
        let Some(index) = control_with_id(&self.controls, id) else {
            return Response::Ignored;
        };
        self.attention.focus = Some(index);
        self.attention.shows_focus = true;
        let is_slider = matches!(self.role(Some(index)), Some(Role::Slider { .. }));
        let is_field = self.role(Some(index)) == Some(Role::TextField);
        match gesture {
            Some(slide @ Gesture::Slide(_)) if is_slider => self.use_control(index, slide),
            Some(Gesture::Click) if !is_slider && !is_field => {
                self.use_control(index, Gesture::Click)
            }
            _ => Response::Redraw,
        }
    }
}
