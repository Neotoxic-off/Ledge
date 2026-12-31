//! The power panel: one row per way to leave, then the batteries of the devices.

use std::{rc::Rc, time::Instant};

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    Exit, Power, PowerState,
    confirmation::{Answer, Confirmation},
};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const WIDTH: f32 = 320.0;
const PADDING: f32 = 16.0;
const ROW: f32 = 48.0;
const GAP: f32 = 4.0;
const LINE: f32 = 32.0;
const CANCEL_WIDTH: f32 = 96.0;
const SIGN_WIDTH: f32 = 48.0;
/// The battery of a device.
/// From here a battery asks to be charged.
const LOW: u8 = 20;
const RING: f32 = 18.0;
const RING_WIDTH: f32 = 3.0;
const LABEL_INSET: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Choose(Exit),
    Cancel,
}

pub struct PowerView {
    power: Rc<Power>,
    state: PowerState,
    question: Confirmation,
}

impl PowerView {
    pub fn new(power: Rc<Power>) -> Self {
        power.read_devices();
        Self {
            state: power.state(),
            power,
            question: Confirmation::default(),
        }
    }

    fn choose(&mut self, exit: Exit) -> Response {
        match self.question.choose(exit, Instant::now()) {
            Answer::Asked => Response::Redraw,
            Answer::TooSoon => Response::Ignored,
            Answer::Leave(chosen) => {
                self.power.leave(chosen);
                // The other exits can be refused: the panel stays to tell it.
                if matches!(chosen, Exit::Lock | Exit::Sleep) {
                    Response::Close
                } else {
                    Response::Redraw
                }
            }
        }
    }

    fn draw_exit(&self, ui: &mut Ui<'_, '_, PowerAction>, exit: Exit, area: Rect) -> Result<()> {
        let action = PowerAction::Choose(exit);
        if !self.question.is_about(exit) {
            let slot = Slot {
                area,
                name: exit.name(),
                action,
            };
            ui.choice(slot, false);
            ui.icon(
                exit.sign(),
                Rect::new(area.x, area.y, SIGN_WIDTH, area.height),
            )?;
            let words = Rect::new(
                area.x + SIGN_WIDTH,
                area.y,
                area.width - SIGN_WIDTH - LABEL_INSET,
                area.height,
            );
            return ui.text(exit.name(), words, TextRole::Body);
        }
        // The same place in the order of the controls, so that Enter twice is enough.
        ui.danger_button(Slot {
            area: Rect::new(area.x, area.y, area.width - CANCEL_WIDTH - GAP, area.height),
            name: &format!("{} now", exit.name()),
            action,
        })?;
        ui.button(Slot {
            area: Rect::new(
                area.right() - CANCEL_WIDTH,
                area.y,
                CANCEL_WIDTH,
                area.height,
            ),
            name: "Cancel",
            action: PowerAction::Cancel,
        })
    }
}

impl View for PowerView {
    type Action = PowerAction;

    fn name(&self) -> &'static str {
        "Ledge power"
    }

    fn size(&self) -> PanelSize {
        let exits = Exit::ALL.iter().map(|_| ROW + GAP);
        let devices = self.state.devices.iter().map(|_| LINE + GAP);
        let refusal = self.state.refused.iter().map(|_| LINE + GAP);
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + exits.chain(devices).chain(refusal).sum::<f32>(),
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, PowerAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        for exit in Exit::ALL {
            self.draw_exit(ui, exit, rows.row(ROW))?;
        }
        for device in &self.state.devices {
            let line = indented(rows.row(LINE));
            draw_battery(ui, line, device.charge.0)?;
            let name = Rect::new(line.x + LINE, line.y, line.width - LINE, line.height);
            ui.note(&device.name, name, Align::Left)?;
            ui.note(&format!("{}%", device.charge.0), line, Align::Right)?;
        }
        if let Some(exit) = self.state.refused {
            let sentence = format!("Windows refused: {}.", exit.name().to_lowercase());
            ui.note(&sentence, indented(rows.row(LINE)), Align::Left)?;
        }
        Ok(())
    }

    fn act(&mut self, action: PowerAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            PowerAction::Choose(exit) => self.choose(exit),
            PowerAction::Cancel => {
                self.question.cancel();
                Response::Redraw
            }
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.power.state();
        let has_changed = self.state != latest;
        self.state = latest;
        has_changed
    }
}

fn draw_battery(ui: &Ui<'_, '_, PowerAction>, line: Rect, charge: u8) -> Result<()> {
    let top = line.y + (line.height - RING) / 2.0;
    let ring = Rect::new(line.x, top, RING, RING);
    let color = if charge < LOW {
        ui.theme.danger
    } else {
        ui.theme.accent
    };
    ui.canvas.arc(ring, 1.0, RING_WIDTH, ui.theme.track)?;
    let part = f32::from(charge) / 100.0;
    ui.canvas.arc(ring, part, RING_WIDTH, color)
}

const fn indented(area: Rect) -> Rect {
    Rect::new(
        area.x + LABEL_INSET,
        area.y,
        area.width - 2.0 * LABEL_INSET,
        area.height,
    )
}
