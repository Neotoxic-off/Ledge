//! The bar from the keyboard: Tab and the arrows go from sign to sign, Enter or Space uses one, the
//! up or down arrow or Shift+Enter opens its menu, Alt+Shift with an arrow moves the pill.

use std::time::Instant;

use ledge_win::{
    automation::NodeId,
    surface::{Button, Key, KeyPress},
    windows_list::{self, WindowId},
};

use super::{Bar, BarRequest, PillKind, content::PillAction, dragging::give_back};

/// The sign that has the keyboard: its pill, and its position there.
type Place = (PillKind, usize);

pub struct Keyboard {
    place: Place,
    /// The window that had the keyboard before.
    previous: Option<WindowId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Back,
    Forward,
}

impl Bar {
    /// Gives the keyboard to the first sign of the bar, or back when the bar has it.
    pub fn take_keyboard(&mut self) {
        if self.keyboard.is_some() {
            return self.leave_keyboard();
        }
        // Behind a full-screen app nobody would see where the keyboard is.
        if self.is_aside {
            return;
        }
        if let Some(&first) = self.stops().first() {
            self.go_to(first);
        }
    }

    /// Goes to the sign that a screen reader designates.
    pub(super) fn focus_node(&mut self, pill: usize, id: NodeId) {
        let pill = &self.pills[pill];
        if let Some(control) = pill.control_with_id(id) {
            self.go_to((pill.kind, control));
        }
    }

    /// The window of the pill takes the keyboard too: screen readers only follow that one.
    fn go_to(&mut self, place: Place) {
        let (last, previous) = match self.keyboard.take() {
            Some(keyboard) => (Some(keyboard.place.0), keyboard.previous),
            None => (None, windows_list::foreground()),
        };
        // Known before the last pill reports that it lost the keyboard.
        self.keyboard = Some(Keyboard { place, previous });
        if last != Some(place.0) {
            let pill = self.pills.iter().find(|pill| pill.kind == place.0);
            if !pill.is_some_and(|pill| pill.surface().focus()) {
                return self.leave_keyboard();
            }
        }
        self.show_focus();
        self.show_windows();
    }

    /// Shows the windows of the app that has the keyboard, as the pointer does.
    fn show_windows(&mut self) {
        let place = self.keyboard.as_ref().map(|keyboard| keyboard.place);
        let app = place.and_then(|(kind, control)| {
            let pill = self.pills.iter().find(|pill| pill.kind == kind)?;
            match pill.press(control, Button::Left)? {
                PillAction::ActivateApp(app) => self.app_number(app),
                _ => None,
            }
        });
        self.hover.point(app.map(|app| app.key), Instant::now());
    }

    pub(super) fn press_key(&mut self, press: KeyPress) -> Option<BarRequest> {
        if self.is_dragging() {
            if press.key == Key::Escape {
                self.cancel_drag();
            }
            return None;
        }
        let (kind, control) = self.keyboard.as_ref()?.place;
        match (press.key, way_of(press)) {
            (_, Some(way)) if press.has_alt && press.has_shift => self.move_pill(kind, way),
            (_, Some(way)) => self.step(way),
            (Key::Enter | Key::Space, _) if !press.has_shift => {
                self.use_sign((kind, control), Button::Left)
            }
            (Key::Enter | Key::Space | Key::Up | Key::Down, _) => {
                self.use_sign((kind, control), Button::Right)
            }
            (Key::Escape, _) => {
                self.leave_keyboard();
                None
            }
            _ => None,
        }
    }

    pub(super) fn lose_keyboard(&mut self, pill: PillKind) {
        let place = self.keyboard.as_ref().map(|keyboard| keyboard.place);
        // The keyboard may have gone to another pill.
        if place.is_some_and(|(kind, _)| kind == pill) {
            self.keyboard = None;
            self.show_focus();
            self.hover.point(None, Instant::now());
        }
        self.abandon_drag(pill);
    }

    fn leave_keyboard(&mut self) {
        if let Some(keyboard) = self.keyboard.take() {
            give_back(keyboard.previous);
            self.hover.dismiss();
        }
        self.show_focus();
    }

    fn use_sign(&mut self, (kind, control): Place, button: Button) -> Option<BarRequest> {
        let pill = self.pills.iter().find(|pill| pill.kind == kind)?;
        let action = pill.press(control, button)?;
        // What stays in the bar keeps the keyboard. Anything else opens something: when it closes,
        // the keyboard must go back to where it was before the bar.
        if !matches!(action, PillAction::ToggleTray | PillAction::Status(_)) {
            self.leave_keyboard();
        }
        self.request(kind, action)
    }

    fn step(&mut self, way: Way) -> Option<BarRequest> {
        let stops = self.stops();
        let place = self.keyboard.as_ref()?.place;
        self.go_to(neighbour(&stops, place, way)?);
        None
    }

    fn move_pill(&self, kind: PillKind, way: Way) -> Option<BarRequest> {
        let mut shown = self.shown_modules();
        let moved = kind.module();
        let from = shown.iter().position(|module| *module == moved)?;
        let to = match way {
            Way::Back => from.checked_sub(1)?,
            Way::Forward => from + 1,
        };
        if to >= shown.len() {
            return None;
        }
        shown.swap(from, to);
        Some(BarRequest::MovePill { moved, shown })
    }

    /// Every sign that can have the keyboard, from left to right.
    fn stops(&self) -> Vec<Place> {
        let shown = self.pills.iter().filter(|pill| pill.has_content());
        shown
            .flat_map(|pill| (0..pill.control_count()).map(|control| (pill.kind, control)))
            .collect()
    }

    fn show_focus(&mut self) {
        let place = self.keyboard.as_ref().map(|keyboard| keyboard.place);
        for pill in &mut self.pills {
            let focus = place.filter(|(kind, _)| *kind == pill.kind);
            pill.set_focus(focus.map(|(_, control)| control));
        }
    }
}

const fn way_of(press: KeyPress) -> Option<Way> {
    match press.key {
        Key::Left => Some(Way::Back),
        Key::Tab if press.has_shift => Some(Way::Back),
        Key::Right | Key::Tab => Some(Way::Forward),
        _ => None,
    }
}

/// The next stop, round the ends. A stop that is gone leads to the first one.
fn neighbour(stops: &[Place], place: Place, way: Way) -> Option<Place> {
    let Some(index) = stops.iter().position(|stop| *stop == place) else {
        return stops.first().copied();
    };
    let next = match way {
        Way::Back => index.checked_sub(1).unwrap_or(stops.len() - 1),
        Way::Forward => (index + 1) % stops.len(),
    };
    stops.get(next).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_through_every_pill_and_round_the_ends() {
        let stops = [
            (PillKind::Apps, 0),
            (PillKind::Apps, 1),
            (PillKind::Clock, 0),
        ];
        let next = |place, way| neighbour(&stops, place, way);
        assert_eq!(next(stops[1], Way::Forward), Some(stops[2]));
        assert_eq!(next(stops[2], Way::Forward), Some(stops[0]));
        assert_eq!(next(stops[0], Way::Back), Some(stops[2]));
        assert_eq!(next((PillKind::Music, 0), Way::Back), Some(stops[0]));
        assert_eq!(neighbour(&[], stops[0], Way::Forward), None);
    }
}
