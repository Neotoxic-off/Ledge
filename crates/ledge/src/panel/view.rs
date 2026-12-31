//! What a panel shows, and how input reaches its controls.

mod assist;
mod pointer;
#[cfg(test)]
mod tests;

use std::time::Instant;

use ledge_core::spring::{Motion, Purpose, Spring};
use ledge_win::{
    Result,
    automation::{Assist, Tree},
    canvas::{Canvas, Heard},
    surface::{Button, Key, KeyPress},
};

use super::{
    PanelSize,
    geometry::to_single,
    keys::{KeyHint, draw_keys},
};
use crate::ui::{Attention, Control, Gesture, Place, Point, Role, Theme, Ui};

/// How far an arrow key moves a slider.
const KEY_STEP: f32 = 1.0;
/// The light under the pointer, when the button is down.
const PRESSED: f32 = 2.0;
/// How many notches of the wheel a page key is worth.
const PAGE_STEPS: f32 = 5.0;

/// What the panel must do after an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Ignored,
    Redraw,
    Close,
}

/// The content of a panel. It is redrawn as a whole and never blocks: slow work goes through a
/// worker.
pub trait View {
    /// What its controls do.
    type Action: Copy;

    /// What screen readers announce when the panel opens.
    fn name(&self) -> &'static str;

    fn size(&self) -> PanelSize;

    fn draw(&mut self, ui: &mut Ui<'_, '_, Self::Action>) -> Result<()>;

    fn act(&mut self, action: Self::Action, gesture: Gesture) -> Response;

    /// A key that no control used.
    fn press_key(&mut self, _press: KeyPress) -> Response {
        Response::Ignored
    }

    /// A character typed while no text field has the keyboard.
    fn type_character(&mut self, _character: char) -> Response {
        Response::Ignored
    }

    /// The keys of this panel, for the page that F1 shows.
    fn keys(&self) -> &'static [KeyHint] {
        &[]
    }

    /// The wheel turned where no slider is; positive steps go up.
    fn scroll(&mut self, _point: Point, _steps: f32) -> Response {
        Response::Ignored
    }

    fn set_motion(&mut self, _motion: Motion) {}

    /// Something still slides: the view must be drawn again.
    fn is_moving(&self) -> bool {
        false
    }

    /// A worker reported something. Returns true when the view must be drawn again.
    fn refresh(&mut self) -> bool {
        false
    }
}

/// An input in the coordinates of the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewInput {
    Point(Point),
    Leave,
    Press(Point),
    Release(Point, Button),
    Wheel(Point, f32),
    Key(KeyPress),
    Type(char),
    Assist(Assist),
}

/// A view of any kind, with the state that every view needs.
pub trait Host {
    fn name(&self) -> &'static str;
    fn size(&self) -> PanelSize;
    fn draw(&mut self, canvas: &Canvas, theme: Theme) -> Result<()>;
    fn handle(&mut self, input: ViewInput) -> Response;
    fn refresh(&mut self) -> bool;
    fn set_motion(&mut self, motion: Motion);
    /// The light under the pointer still grows: the view must be drawn again.
    fn is_moving(&self) -> bool;
    /// What the last drawing says. `None` while nobody reads the panel.
    fn tree(&self, place: Place) -> Option<Tree>;
}

pub struct Hosted<V: View> {
    view: V,
    /// As they were last drawn.
    controls: Vec<Control<V::Action>>,
    attention: Attention,
    /// The control under the pointer when the left button went down.
    pressed: Option<usize>,
    /// How bright the control under the pointer is, from 0 to 1.
    glow: Spring,
    motion: Motion,
    shows_keys: bool,
    heard: Option<Heard>,
}

impl<V: View + 'static> Hosted<V> {
    pub fn boxed(view: V) -> Box<dyn Host> {
        Box::new(Self::new(view, Instant::now()))
    }
}

impl<V: View> Hosted<V> {
    const fn new(view: V, now: Instant) -> Self {
        Self {
            view,
            controls: Vec::new(),
            attention: Attention {
                pointer: None,
                focus: Some(0),
                shows_focus: false,
            },
            pressed: None,
            glow: Spring::new(1.0, Motion::Off, now),
            motion: Motion::Off,
            shows_keys: false,
            heard: None,
        }
    }

    /// Returns true when the view asked to be drawn once more.
    fn draw_once(&mut self, canvas: &Canvas, theme: Theme) -> Result<bool> {
        let glow = to_single(self.glow.sample(Instant::now()).position);
        let strength = if self.pressed.is_some() { PRESSED } else { 1.0 };
        let mut ui = Ui::new(canvas, theme, self.attention).with_glow(glow * strength);
        if self.shows_keys {
            return draw_keys(&ui, self.view.size(), self.view.keys()).map(|()| false);
        }
        self.view.draw(&mut ui)?;
        let must_repeat = ui.must_repeat();
        self.attention.focus = ui.focus();
        self.controls = ui.into_controls();
        Ok(must_repeat)
    }

    /// The light starts again from nothing on another control.
    fn light_up(&mut self) {
        let now = Instant::now();
        self.glow = Spring::new(0.0, self.motion, now);
        self.glow.retarget_for(Purpose::Quick, 1.0, now);
    }

    fn use_control(&mut self, index: usize, gesture: Gesture) -> Response {
        match self.controls.get(index) {
            Some(control) => self.view.act(control.action, gesture),
            None => Response::Ignored,
        }
    }

    fn role(&self, index: Option<usize>) -> Option<Role> {
        self.controls.get(index?).map(|control| control.role)
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.key == Key::F1 {
            self.shows_keys = true;
            return Response::Redraw;
        }
        let response = self.press_key_on_focus(press);
        if response != Response::Ignored {
            return response;
        }
        let from_view = self.view.press_key(press);
        if from_view != Response::Ignored {
            return from_view;
        }
        match press.key {
            Key::Escape => Response::Close,
            Key::Tab => self.move_focus(!press.has_shift),
            Key::Up => self.move_focus(false),
            Key::Down => self.move_focus(true),
            Key::PageUp => self.turn_page(PAGE_STEPS),
            Key::PageDown => self.turn_page(-PAGE_STEPS),
            _ => Response::Ignored,
        }
    }

    /// Moves the list or the text in the middle of the view, as the wheel would.
    fn turn_page(&mut self, steps: f32) -> Response {
        let size = self.view.size();
        let middle = Point {
            x: size.width / 2.0,
            y: size.height / 2.0,
        };
        self.view.scroll(middle, steps)
    }

    fn press_key_on_focus(&mut self, press: KeyPress) -> Response {
        let Some(index) = self.attention.focus else {
            return Response::Ignored;
        };
        match (self.role(self.attention.focus), press.key) {
            (Some(Role::TextField), _) => self.use_control(index, Gesture::Edit(press)),
            (Some(Role::Slider { .. }), Key::Right) => {
                self.use_control(index, Gesture::Step(KEY_STEP))
            }
            (Some(Role::Slider { .. }), Key::Left) => {
                self.use_control(index, Gesture::Step(-KEY_STEP))
            }
            // Before the first Tab no control looks focused, so Enter must not press one.
            (Some(_), Key::Enter | Key::Space) if self.attention.shows_focus => {
                self.use_control(index, Gesture::Click)
            }
            _ => Response::Ignored,
        }
    }

    fn move_focus(&mut self, is_forward: bool) -> Response {
        let count = self.controls.len();
        if count == 0 {
            return Response::Ignored;
        }
        self.attention.focus = Some(match self.attention.focus {
            // The first press shows where the focus already is.
            Some(index) if !self.attention.shows_focus => index.min(count - 1),
            Some(index) if is_forward => (index + 1) % count,
            Some(index) => (index + count - 1) % count,
            None => 0,
        });
        self.attention.shows_focus = true;
        Response::Redraw
    }

    fn type_character(&mut self, character: char) -> Response {
        match (self.attention.focus, self.role(self.attention.focus)) {
            (Some(index), Some(Role::TextField)) => {
                self.use_control(index, Gesture::Type(character))
            }
            _ => self.view.type_character(character),
        }
    }

    /// Any key or click closes the page of the keys, and does nothing else.
    fn leave_keys(&mut self, input: ViewInput) -> Response {
        match input {
            ViewInput::Press(_) | ViewInput::Key(_) => {
                self.shows_keys = false;
                Response::Redraw
            }
            _ => Response::Ignored,
        }
    }
}

impl<V: View> Host for Hosted<V> {
    fn name(&self) -> &'static str {
        self.view.name()
    }

    fn size(&self) -> PanelSize {
        self.view.size()
    }

    fn draw(&mut self, canvas: &Canvas, theme: Theme) -> Result<()> {
        if self.draw_once(canvas, theme)? {
            canvas.fill(self.view.size().area(), 0.0, theme.background);
            // Only the second drawing is on the screen.
            drop(canvas.take_heard());
            self.draw_once(canvas, theme)?;
        }
        self.heard = canvas.take_heard();
        Ok(())
    }

    fn handle(&mut self, input: ViewInput) -> Response {
        if input == ViewInput::Assist(Assist::Listen) {
            return Response::Redraw;
        }
        if self.shows_keys {
            return self.leave_keys(input);
        }
        match input {
            ViewInput::Point(point) => self.point_at(Some(point)),
            ViewInput::Leave => self.point_at(None),
            ViewInput::Press(point) => self.press(point),
            ViewInput::Release(point, button) => self.release(point, button),
            ViewInput::Wheel(point, steps) => self.turn_wheel(point, steps),
            ViewInput::Key(press) => self.press_key(press),
            ViewInput::Type(character) => self.type_character(character),
            ViewInput::Assist(assist) => self.assist(assist),
        }
    }

    fn refresh(&mut self) -> bool {
        self.view.refresh()
    }

    fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
        self.view.set_motion(motion);
    }

    fn is_moving(&self) -> bool {
        !self.glow.is_settled(Instant::now()) || self.view.is_moving()
    }

    fn tree(&self, place: Place) -> Option<Tree> {
        self.heard.as_ref().map(|heard| self.spoken(heard, place))
    }
}
