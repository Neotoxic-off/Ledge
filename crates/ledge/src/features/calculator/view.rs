//! The calculator panel: a line, its result, and the keys. The wheel goes back in the tape.

use std::rc::Rc;

use ledge_win::{
    Result,
    canvas::{Align, Rect},
    clipboard,
    surface::{Key, KeyPress},
};

use super::Calculator;
use crate::{
    panel::{KeyHint, PanelSize, Response, View},
    ui::{Gesture, Point, Slot, TextField, TextRole, Ui},
};

const SIZE: PanelSize = PanelSize {
    width: 322.0,
    height: 412.0,
};
const PADDING: f32 = 16.0;
const LINE: f32 = 40.0;
const FIGURE: f32 = 56.0;
const BUTTON: f32 = 32.0;
const KEY_WIDTH: f32 = 68.0;
const KEY_HEIGHT: f32 = 48.0;
const GAP: f32 = 6.0;
const COPY_ICON: char = '\u{E8C8}';

const KEYPAD: [[char; 4]; 5] = [
    ['C', '(', ')', '÷'],
    ['7', '8', '9', '×'],
    ['4', '5', '6', '−'],
    ['1', '2', '3', '+'],
    ['0', '.', '%', '='],
];

const KEYS: &[KeyHint] = &[
    KeyHint::new("Enter, =", "Compute"),
    KeyHint::new("+ - * /", "Go on from the last result"),
    KeyHint::new("Up, Down", "Earlier or later results"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalculatorAction {
    Line,
    Press(char),
    /// Puts the result on display in the line.
    Reuse,
    Copy,
}

pub struct CalculatorView {
    calculator: Rc<Calculator>,
    line: TextField,
    /// The past calculation on display, 0 being the last one.
    age: usize,
    problem: String,
}

impl CalculatorView {
    pub fn new(calculator: Rc<Calculator>) -> Self {
        Self {
            calculator,
            line: TextField::default(),
            age: 0,
            problem: String::new(),
        }
    }

    fn is_typing(&self) -> bool {
        !self.line.text().trim().is_empty()
    }

    /// The result on display, ready to be copied or typed.
    fn result(&self) -> Option<ledge_core::calculator::Number> {
        if self.is_typing() {
            return self.calculator.preview(self.line.text());
        }
        self.calculator.entry(self.age).map(|entry| entry.result)
    }

    fn press(&mut self, key: char) -> Response {
        self.problem.clear();
        match key {
            '=' => return self.compute(),
            'C' => self.line.clear(),
            _ => self.line.insert(key.encode_utf8(&mut [0; 4])),
        }
        self.age = 0;
        Response::Redraw
    }

    fn compute(&mut self) -> Response {
        match self.calculator.compute(self.line.text()) {
            // The line is free for the next one, which can start with an operator.
            Ok(_) => self.line.clear(),
            Err(error) => self.problem = error.to_string(),
        }
        self.age = 0;
        Response::Redraw
    }

    /// Goes back in the tape, or forward.
    fn browse(&mut self, is_older: bool) -> Response {
        let age = if is_older {
            self.age + 1
        } else {
            self.age.saturating_sub(1)
        };
        if self.is_typing() || age == self.age || self.calculator.entry(age).is_none() {
            return Response::Ignored;
        }
        self.age = age;
        Response::Redraw
    }

    fn edit(&mut self, gesture: Gesture) -> Response {
        if gesture == Gesture::Type('=') {
            return self.compute();
        }
        if self.line.apply(gesture) {
            self.problem.clear();
            return Response::Redraw;
        }
        Response::Ignored
    }

    fn copy(&self) -> Response {
        if let Some(result) = self.result()
            && let Err(error) = clipboard::set_text(&result.to_plain())
        {
            eprintln!("ledge: cannot copy: {error}");
        }
        Response::Ignored
    }

    fn reuse(&mut self) -> Response {
        let Some(result) = self.result() else {
            return Response::Ignored;
        };
        self.line = TextField::new(&result.to_plain());
        Response::Redraw
    }

    fn draw_display(&mut self, ui: &mut Ui<'_, '_, CalculatorAction>, area: Rect) -> Result<()> {
        let past = self
            .calculator
            .entry(self.age)
            .map_or_else(|| "Type a calculation".to_owned(), |entry| entry.expression);
        let line = Slot {
            area: Rect::new(area.x, area.y, area.width, LINE),
            name: "Calculation",
            action: CalculatorAction::Line,
        };
        ui.styled_field(line, &mut self.line, &past, TextRole::Body)?;
        let figure = Rect::new(
            area.x + BUTTON,
            area.y + LINE + GAP,
            area.width - BUTTON,
            FIGURE,
        );
        if self.problem.is_empty() {
            let shown = self.result().map(|result| result.to_string());
            let style = TextRole::Figure.style(ui.theme.text, Align::Right);
            ui.canvas
                .text(shown.as_deref().unwrap_or(""), figure, &style)?;
        } else {
            ui.canvas.alert(&self.problem);
            ui.note(&self.problem, figure, Align::Right)?;
        }
        ui.region(Slot {
            area: figure,
            name: "Use this result",
            action: CalculatorAction::Reuse,
        });
        let copy = Slot {
            area: Rect::new(area.x, figure.y, BUTTON, FIGURE),
            name: "Copy the result",
            action: CalculatorAction::Copy,
        };
        ui.icon_button(copy, COPY_ICON)
    }
}

impl View for CalculatorView {
    type Action = CalculatorAction;

    fn name(&self) -> &'static str {
        "Ledge calculator"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, CalculatorAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        self.draw_display(ui, area)?;
        let mut y = area.bottom() - 5.0 * KEY_HEIGHT - 4.0 * GAP;
        for line in KEYPAD {
            let mut x = area.x;
            for key in line {
                let mut name = [0; 4];
                let slot = Slot {
                    area: Rect::new(x, y, KEY_WIDTH, KEY_HEIGHT),
                    name: key.encode_utf8(&mut name),
                    action: CalculatorAction::Press(key),
                };
                if key == '=' {
                    ui.main_button(slot)?;
                } else {
                    ui.button(slot)?;
                }
                x += KEY_WIDTH + GAP;
            }
            y += KEY_HEIGHT + GAP;
        }
        Ok(())
    }

    fn act(&mut self, action: CalculatorAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (CalculatorAction::Line, _) => self.edit(gesture),
            (CalculatorAction::Press(key), Gesture::Click) => self.press(key),
            (CalculatorAction::Reuse, Gesture::Click) => self.reuse(),
            (CalculatorAction::Copy, Gesture::Click) => self.copy(),
            _ => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Enter => self.compute(),
            Key::Up => self.browse(true),
            Key::Down => self.browse(false),
            _ => Response::Ignored,
        }
    }

    /// The keys of the keyboard work after a click on a button too.
    fn type_character(&mut self, character: char) -> Response {
        self.edit(Gesture::Type(character))
    }

    fn scroll(&mut self, point: Point, steps: f32) -> Response {
        if point.y > PADDING + LINE + GAP + FIGURE {
            return Response::Ignored;
        }
        self.browse(steps > 0.0)
    }
}
