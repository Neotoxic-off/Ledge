use ledge_win::{
    automation::{FieldText, NodeId, Role as Spoken},
    canvas::Rect,
};

use super::*;
use crate::ui::control_ids;

/// Records the gestures its controls receive.
#[derive(Default)]
struct Recorder {
    gestures: Vec<(u8, Gesture)>,
    scrolled: Vec<f32>,
}

impl View for Recorder {
    type Action = u8;

    fn name(&self) -> &'static str {
        "Recorder"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: 100.0,
            height: 100.0,
        }
    }

    fn draw(&mut self, _ui: &mut Ui<'_, '_, u8>) -> Result<()> {
        Ok(())
    }

    fn act(&mut self, action: u8, gesture: Gesture) -> Response {
        self.gestures.push((action, gesture));
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        self.scrolled.push(steps);
        Response::Redraw
    }
}

/// Three controls of 100 by 20, one under the other: a button, a slider and a text field.
fn host() -> Hosted<Recorder> {
    let mut host = Hosted::new(Recorder::default(), Instant::now());
    let roles = [Role::Button, Role::Slider { value: 0.0 }, Role::TextField];
    host.controls = roles
        .into_iter()
        .zip(0_u8..)
        .map(|(role, action)| Control {
            area: Rect::new(0.0, 20.0 * f32::from(action), 100.0, 20.0),
            name: String::new(),
            role,
            text: None,
            action,
        })
        .collect();
    host
}

const fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

const fn key(key: Key) -> ViewInput {
    ViewInput::Key(KeyPress {
        key,
        has_control: false,
        has_shift: false,
        has_alt: false,
    })
}

#[test]
fn a_click_needs_press_and_release_on_the_same_control() {
    let mut host = host();
    host.handle(ViewInput::Press(at(50.0, 10.0)));
    host.handle(ViewInput::Release(at(50.0, 30.0), Button::Left));
    assert_eq!(host.view.gestures, []);
    host.handle(ViewInput::Press(at(50.0, 10.0)));
    host.handle(ViewInput::Release(at(60.0, 10.0), Button::Left));
    assert_eq!(host.view.gestures, [(0, Gesture::Click)]);
}

#[test]
fn a_slider_follows_the_pointer_even_outside() {
    let mut host = host();
    host.handle(ViewInput::Press(at(25.0, 30.0)));
    host.handle(ViewInput::Point(at(300.0, 90.0)));
    host.handle(ViewInput::Release(at(300.0, 90.0), Button::Left));
    host.handle(ViewInput::Point(at(10.0, 30.0)));
    assert_eq!(
        host.view.gestures,
        [(1, Gesture::Slide(0.25)), (1, Gesture::Slide(1.0))]
    );
}

#[test]
fn typing_goes_to_the_focused_field_only() {
    let mut host = host();
    assert_eq!(host.handle(ViewInput::Type('a')), Response::Ignored);
    host.handle(ViewInput::Press(at(5.0, 45.0)));
    host.handle(ViewInput::Type('b'));
    assert_eq!(
        host.view.gestures,
        [
            (2, Gesture::PlaceCaret(at(5.0, 5.0))),
            (2, Gesture::Type('b'))
        ]
    );
}

#[test]
fn the_first_tab_shows_the_focus_then_enter_presses_it() {
    let mut host = host();
    host.handle(key(Key::Enter));
    assert_eq!(host.view.gestures, []);
    host.handle(key(Key::Tab));
    host.handle(key(Key::Enter));
    assert_eq!(host.view.gestures, [(0, Gesture::Click)]);
    host.handle(key(Key::Tab));
    host.handle(key(Key::Right));
    assert_eq!(host.view.gestures[1], (1, Gesture::Step(KEY_STEP)));
}

#[test]
fn dragging_in_a_field_extends_its_selection() {
    let mut host = host();
    host.handle(ViewInput::Press(at(5.0, 45.0)));
    host.handle(ViewInput::Point(at(30.0, 90.0)));
    host.handle(ViewInput::Release(at(30.0, 90.0), Button::Left));
    host.handle(ViewInput::Point(at(40.0, 45.0)));
    assert_eq!(
        host.view.gestures,
        [
            (2, Gesture::PlaceCaret(at(5.0, 5.0))),
            (2, Gesture::ExtendSelection(at(30.0, 50.0)))
        ]
    );
}

#[test]
fn the_page_of_the_keys_closes_first() {
    let mut host = host();
    assert_eq!(host.handle(key(Key::F1)), Response::Redraw);
    assert_eq!(host.handle(key(Key::Escape)), Response::Redraw);
    assert_eq!(host.handle(key(Key::Escape)), Response::Close);
}

#[test]
fn escape_closes_when_nothing_uses_it() {
    assert_eq!(host().handle(key(Key::Escape)), Response::Close);
}

#[test]
fn page_keys_move_what_the_wheel_moves() {
    let mut host = host();
    host.handle(key(Key::PageDown));
    host.handle(key(Key::PageUp));
    assert_eq!(host.view.scrolled, [-PAGE_STEPS, PAGE_STEPS]);
}

#[test]
fn a_screen_reader_uses_each_control_in_its_own_way() {
    let mut host = host();
    let ids = control_ids(&host.controls);
    let ask = |asked: &mut Hosted<Recorder>, assist| asked.handle(ViewInput::Assist(assist));
    ask(&mut host, Assist::Use(ids[0]));
    ask(&mut host, Assist::Set(ids[1], 0.25));
    ask(&mut host, Assist::Set(ids[0], 0.25));
    ask(&mut host, Assist::Use(ids[2]));
    assert_eq!(
        host.view.gestures,
        [(0, Gesture::Click), (1, Gesture::Slide(0.25))]
    );
    assert_eq!(host.attention.focus, Some(2));
    let gone = NodeId(ids[0].0.wrapping_add(1));
    assert_eq!(ask(&mut host, Assist::Use(gone)), Response::Ignored);
}

#[test]
fn a_screen_reader_never_gets_a_hidden_text() {
    let mut host = host();
    host.controls[2].text = Some(FieldText::Masked);
    host.handle(ViewInput::Press(at(5.0, 45.0)));
    let place = Place::whole(1.0);
    let tree = host.spoken(&Heard::default(), place);
    assert_eq!(tree.nodes[2].role, Spoken::Field(FieldText::Masked));
    assert_eq!(tree.focus, Some(tree.nodes[2].id));
}
