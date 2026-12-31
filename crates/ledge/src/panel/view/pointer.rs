//! How the pointer uses the controls of a view.

use std::time::Instant;

use ledge_win::surface::Button;

use super::{Hosted, Response, View};
use crate::ui::{Gesture, Point, Role, control_at};

impl<V: View> Hosted<V> {
    pub(super) fn point_at(&mut self, point: Option<Point>) -> Response {
        let control = |place: Option<Point>| place.and_then(|at| control_at(&self.controls, at));
        let pointed = control(point);
        let has_moved = control(self.attention.pointer) != pointed;
        self.attention.pointer = point;
        if has_moved {
            let motions = self.motions.get_mut();
            motions.point(pointed.is_some(), Instant::now());
        }
        if let (Some(point), Some(index)) = (point, self.pressed) {
            match self.role(Some(index)) {
                Some(Role::Slider { .. }) => return self.slide(index, point),
                Some(Role::TextField) => {
                    let place = self.place_in(index, point);
                    return self.use_control(index, Gesture::ExtendSelection(place));
                }
                _ => {}
            }
        }
        if has_moved {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    pub(super) fn press(&mut self, point: Point) -> Response {
        self.pressed = control_at(&self.controls, point);
        let Some(index) = self.pressed else {
            return Response::Ignored;
        };
        self.attention.focus = Some(index);
        self.attention.shows_focus = false;
        match self.role(self.pressed) {
            Some(Role::Slider { .. }) => self.slide(index, point),
            Some(Role::TextField) => {
                let place = self.place_in(index, point);
                self.use_control(index, Gesture::PlaceCaret(place))
            }
            _ => Response::Redraw,
        }
    }

    pub(super) fn release(&mut self, point: Point, button: Button) -> Response {
        let released_on = control_at(&self.controls, point);
        let gesture = match button {
            Button::Left => {
                let was_pressed = self.pressed.take();
                let is_button = !matches!(
                    self.role(released_on),
                    Some(Role::Slider { .. } | Role::TextField)
                );
                // Leaving the control before releasing cancels the click.
                if released_on != was_pressed || !is_button {
                    return Response::Ignored;
                }
                Gesture::Click
            }
            Button::Middle => Gesture::MiddleClick,
            Button::Right => Gesture::RightClick,
        };
        released_on.map_or(Response::Ignored, |index| self.use_control(index, gesture))
    }

    /// A point seen from the top left corner of a control.
    fn place_in(&self, index: usize, point: Point) -> Point {
        let area = self.controls[index].area;
        point.relative_to(Point {
            x: area.x,
            y: area.y,
        })
    }

    fn slide(&mut self, index: usize, point: Point) -> Response {
        let area = self.controls[index].area;
        let value = ((point.x - area.x) / area.width.max(1.0)).clamp(0.0, 1.0);
        self.use_control(index, Gesture::Slide(value))
    }

    pub(super) fn turn_wheel(&mut self, point: Point, steps: f32) -> Response {
        let index = control_at(&self.controls, point);
        if let (Some(index), Some(Role::Slider { .. })) = (index, self.role(index)) {
            return self.use_control(index, Gesture::Step(steps));
        }
        self.view.scroll(point, steps)
    }
}
