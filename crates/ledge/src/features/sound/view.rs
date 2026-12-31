//! The sound panel: the devices, one slider for the computer, one for each application.

use std::rc::Rc;

use ledge_win::{
    Result,
    audio::{AudioDevice, DeviceRole, Direction, Level, Mute},
    canvas::{Align, Rect},
};

use super::{Channel, DeviceChoice, Sound, SoundState};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const WIDTH: f32 = 340.0;
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const CAPTION: f32 = 24.0;
const ROW: f32 = 44.0;
const DEVICE_ROW: f32 = 36.0;
const GAP: f32 = 2.0;
const BUTTON: f32 = 36.0;
const LABEL_INSET: f32 = 12.0;
/// The list scrolls beyond this height.
const MAX_LIST: f32 = 560.0;
const SOUND_ICON: char = '\u{E767}';
const MUTE_ICON: char = '\u{E74F}';
const CHECK_ICON: char = '\u{E73E}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundAction {
    Volume(Channel),
    Mute(Channel),
    /// The position of the device in its list.
    UseDevice(Direction, usize),
    OpenWindowsSettings,
}

pub struct SoundView {
    sound: Rc<Sound>,
    state: SoundState,
    scroll: Scroll,
}

impl SoundView {
    pub fn new(sound: Rc<Sound>) -> Self {
        sound.set_watched(true);
        Self {
            state: sound.state(),
            sound,
            scroll: Scroll::default(),
        }
    }

    fn list_height(&self) -> f32 {
        let state = &self.state;
        let rows = std::iter::repeat_n(ROW + GAP, 1 + state.apps.len());
        let devices = state.outputs.len() + state.inputs.len();
        let devices = std::iter::repeat_n(DEVICE_ROW + GAP, devices);
        let refusal = match state.choice {
            DeviceChoice::Possible => 0.0,
            DeviceChoice::Refused => CAPTION + DEVICE_ROW + 2.0 * GAP,
        };
        2.0 * (CAPTION + GAP) + refusal + rows.chain(devices).sum::<f32>()
    }
}

impl View for SoundView {
    type Action = SoundAction;

    fn name(&self) -> &'static str {
        "Ledge sound"
    }

    fn size(&self) -> PanelSize {
        let list = self.list_height().min(MAX_LIST);
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + list,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, SoundAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), 0.0);
        ui.text("Sound", rows.row(TITLE), TextRole::BodyStrong)?;
        let height = self.list_height();
        let state = &self.state;
        ui.scrolled(rows.rest(), height, &mut self.scroll, |ui, content| {
            let mut places = Rows::new(content, GAP);
            match state.master {
                Some(level) => {
                    draw_channel(ui, places.row(ROW), Channel::Master, ("Volume", level))?;
                }
                None => ui.note("Connect a sound device", places.row(ROW), Align::Left)?,
            }
            state.apps.iter().try_for_each(|app| {
                let channel = Channel::App(app.process);
                draw_channel(ui, places.row(ROW), channel, (&app.name, app.level))
            })?;
            draw_devices(ui, &mut places, Direction::Output, &state.outputs)?;
            draw_devices(ui, &mut places, Direction::Input, &state.inputs)?;
            draw_refusal(ui, &mut places, state.choice)
        })
    }

    fn act(&mut self, action: SoundAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (SoundAction::Volume(channel), Gesture::Slide(value)) => {
                self.sound.set_volume(channel, value);
            }
            (SoundAction::Volume(channel), Gesture::Step(steps)) => {
                self.sound.turn(channel, steps);
            }
            (SoundAction::Mute(channel), Gesture::Click) => self.sound.toggle_mute(channel),
            (SoundAction::UseDevice(direction, index), Gesture::Click) => {
                if let Some(device) = self.state.devices(direction).get(index) {
                    self.sound.use_device(&device.id);
                }
            }
            (SoundAction::OpenWindowsSettings, Gesture::Click) => {
                self.sound.open_windows_settings();
                return Response::Close;
            }
            _ => return Response::Ignored,
        }
        self.state = self.sound.state();
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.sound.state();
        let has_changed = self.state != latest;
        self.state = latest;
        has_changed
    }
}

impl Drop for SoundView {
    fn drop(&mut self) {
        self.sound.set_watched(false);
    }
}

/// The devices of one kind, the one in use marked with a check.
/// Two screens of the same model have the same name: the next ones get a number.
fn numbered(devices: &[AudioDevice], index: usize) -> String {
    let Some(device) = devices.get(index) else {
        return String::new();
    };
    let before = devices.iter().take(index);
    match before.filter(|other| other.name == device.name).count() {
        0 => device.name.clone(),
        earlier => format!("{} {}", device.name, earlier + 1),
    }
}

fn draw_devices(
    ui: &mut Ui<'_, '_, SoundAction>,
    places: &mut Rows,
    direction: Direction,
    devices: &[AudioDevice],
) -> Result<()> {
    let caption = match direction {
        Direction::Output => "Output",
        Direction::Input => "Input",
    };
    ui.note(caption, places.row(CAPTION), Align::Left)?;
    for (index, device) in devices.iter().enumerate() {
        let area = places.row(DEVICE_ROW);
        let is_used = device.role == DeviceRole::Default;
        let name = numbered(devices, index);
        let slot = Slot {
            area,
            name: &name,
            action: SoundAction::UseDevice(direction, index),
        };
        ui.quiet_choice(slot, is_used);
        let mark = Rect::new(area.right() - BUTTON, area.y, BUTTON, area.height);
        let label = Rect::new(
            area.x + LABEL_INSET,
            area.y,
            area.width - LABEL_INSET - BUTTON,
            area.height,
        );
        ui.text(&name, label, TextRole::Label)?;
        if is_used {
            ui.icon(CHECK_ICON, mark)?;
        }
    }
    Ok(())
}

fn draw_refusal(
    ui: &mut Ui<'_, '_, SoundAction>,
    places: &mut Rows,
    choice: DeviceChoice,
) -> Result<()> {
    if choice == DeviceChoice::Possible {
        return Ok(());
    }
    let sentence = "This version of Windows keeps the choice of the device for itself.";
    ui.note(sentence, places.row(CAPTION), Align::Left)?;
    ui.button(Slot {
        area: places.row(DEVICE_ROW),
        name: "Open sound settings",
        action: SoundAction::OpenWindowsSettings,
    })
}

/// A slider with its label, its percentage and its mute button.
fn draw_channel(
    ui: &mut Ui<'_, '_, SoundAction>,
    row: Rect,
    channel: Channel,
    (name, level): (&str, Level),
) -> Result<()> {
    let slider = Rect::new(row.x, row.y, row.width - BUTTON - GAP, row.height);
    let slot = Slot {
        area: slider,
        name,
        action: SoundAction::Volume(channel),
    };
    let (state, glyph, verb) = match level.mute {
        Mute::Audible => (percentage(level), SOUND_ICON, "Mute"),
        Mute::Muted => ("Muted".to_owned(), MUTE_ICON, "Unmute"),
    };
    ui.slider(slot, level.volume.value(), &state)?;
    let button = Slot {
        area: Rect::new(slider.right() + GAP, row.y, BUTTON, row.height),
        name: &format!("{verb} {name}"),
        action: SoundAction::Mute(channel),
    };
    ui.icon_button(button, glyph)
}

fn percentage(level: Level) -> String {
    format!("{:.0}%", level.volume.value() * 100.0)
}

#[cfg(test)]
mod tests {
    use ledge_win::audio::AudioDeviceId;

    use super::*;

    #[test]
    fn devices_with_the_same_name_are_told_apart() {
        let device = |name: &str| AudioDevice {
            id: AudioDeviceId(String::new()),
            name: name.to_owned(),
            role: DeviceRole::Other,
        };
        let devices = ["Screen", "Speakers", "Screen"].map(device);
        let names = [0, 1, 2].map(|index| numbered(&devices, index));
        assert_eq!(names, ["Screen", "Speakers", "Screen 2"]);
    }
}
