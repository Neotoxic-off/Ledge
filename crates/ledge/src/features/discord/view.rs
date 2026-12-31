//! The call panel: microphone, sound, devices and hanging up.

use std::rc::Rc;

use ledge_net::discord::{DeviceList, Microphone, Sound};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{
    CallLink, CallState, Calls,
    setup_page::{self, SetupPage},
    worker::Request,
};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const WIDTH: f32 = 400.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TITLE: f32 = 28.0;
const LINE: f32 = 20.0;
const HELP: f32 = 76.0;
const ROW: f32 = 40.0;
const DEVICES: f32 = 264.0;
const DEVICE: f32 = 36.0;
const INSET: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallAction {
    ToggleMicrophone,
    ToggleSound,
    /// The position of the device in its list.
    SelectInput(usize),
    SelectOutput(usize),
    HangUp,
    Authorize,
    ShowSetup,
    EditApplication,
    EditSecret,
    OpenDeveloperPage,
    SaveApplication,
}

pub struct CallView {
    calls: Rc<Calls>,
    state: CallState,
    /// The form of the application, while it is open.
    setup: Option<SetupPage>,
    seen: u64,
    scroll: Scroll,
}

impl CallView {
    pub fn new(calls: Rc<Calls>) -> Self {
        let state = calls.state();
        let setup = (state.link == CallLink::NotConfigured).then(|| SetupPage::new(&calls));
        Self {
            seen: calls.revision.get(),
            calls,
            state,
            setup,
            scroll: Scroll::default(),
        }
    }

    fn draw_controls(&mut self, ui: &mut Ui<'_, '_, CallAction>, rows: &mut Rows) -> Result<()> {
        let settings = &self.state.settings;
        let microphone = Slot {
            area: rows.row(ROW),
            name: "Microphone",
            action: CallAction::ToggleMicrophone,
        };
        ui.toggle(microphone, settings.microphone == Microphone::On)?;
        let sound = Slot {
            area: rows.row(ROW),
            name: "Sound",
            action: CallAction::ToggleSound,
        };
        ui.toggle(sound, settings.sound == Sound::On)?;
        let (input, output) = (&settings.input, &settings.output);
        let height = devices_height(input) + devices_height(output);
        ui.scrolled(
            rows.row(DEVICES),
            height,
            &mut self.scroll,
            |ui, content| {
                let mut places = Rows::new(content, 0.0);
                draw_devices(ui, &mut places, input, CallAction::SelectInput)?;
                draw_devices(ui, &mut places, output, CallAction::SelectOutput)
            },
        )?;
        if self.state.channel.is_some() {
            ui.danger_button(Slot {
                area: rows.row(ROW),
                name: "Hang up",
                action: CallAction::HangUp,
            })?;
        }
        Ok(())
    }

    fn draw_obstacle(&self, ui: &mut Ui<'_, '_, CallAction>, rows: &mut Rows) -> Result<()> {
        ui.paragraph(self.state.link.explanation(), rows.row(HELP))?;
        let button = match self.state.link {
            CallLink::NeedsPermission => Some("Ask Discord"),
            CallLink::Refused(_) => Some("Try again"),
            _ => None,
        };
        if let Some(name) = button {
            ui.main_button(Slot {
                area: rows.row(ROW),
                name,
                action: CallAction::Authorize,
            })?;
        }
        let more = [
            ("Discord page", CallAction::OpenDeveloperPage),
            ("Application", CallAction::ShowSetup),
        ];
        ui.buttons(rows.row(ROW), &more)
    }

    fn save(&mut self) {
        if let Some(page) = &mut self.setup
            && page.save(&self.calls)
        {
            self.setup = None;
            // Shown until the worker answers.
            self.state.link = CallLink::NotRunning;
        }
    }

    fn select(&self, action: CallAction) {
        let settings = &self.state.settings;
        let find = |list: &DeviceList, index: usize| {
            let device = list.devices.get(index);
            device.map(|device| device.id.clone())
        };
        let request = match action {
            CallAction::SelectInput(index) => {
                find(&settings.input, index).map(Request::SelectInput)
            }
            CallAction::SelectOutput(index) => {
                find(&settings.output, index).map(Request::SelectOutput)
            }
            _ => None,
        };
        if let Some(request) = request {
            self.calls.request(request);
        }
    }
}

impl View for CallView {
    type Action = CallAction;

    fn name(&self) -> &'static str {
        "Ledge call"
    }

    fn size(&self) -> PanelSize {
        let content = if self.setup.is_some() {
            setup_page::HEIGHT
        } else if self.state.link == CallLink::Ready {
            LINE + 3.0 * ROW + DEVICES + 4.0 * GAP
        } else {
            HELP + 2.0 * ROW + 2.0 * GAP
        };
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + GAP + content,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, CallAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        ui.text("Discord call", rows.row(TITLE), TextRole::BodyStrong)?;
        if let Some(page) = &mut self.setup {
            return page.draw(ui, rows.rest());
        }
        if self.state.link != CallLink::Ready {
            return self.draw_obstacle(ui, &mut rows);
        }
        let channel = self.state.channel.as_ref();
        let place = channel.map_or("Not in a call", |channel| channel.name.as_str());
        ui.note(place, rows.row(LINE), Align::Left)?;
        self.draw_controls(ui, &mut rows)
    }

    fn act(&mut self, action: CallAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            let page = self.setup.as_mut();
            return if page.is_some_and(|page| page.edit(action, gesture)) {
                Response::Redraw
            } else {
                Response::Ignored
            };
        }
        let settings = &mut self.state.settings;
        match action {
            CallAction::ToggleMicrophone => {
                settings.microphone = match settings.microphone {
                    Microphone::On => Microphone::Muted,
                    Microphone::Muted => Microphone::On,
                };
                self.calls
                    .request(Request::SetMicrophone(settings.microphone));
            }
            CallAction::ToggleSound => {
                settings.sound = match settings.sound {
                    Sound::On => Sound::Deafened,
                    Sound::Deafened => Sound::On,
                };
                self.calls.request(Request::SetSound(settings.sound));
            }
            CallAction::HangUp => self.calls.request(Request::HangUp),
            CallAction::Authorize => self.calls.request(Request::Authorize),
            CallAction::OpenDeveloperPage => self.calls.request(Request::OpenDeveloperPage),
            CallAction::ShowSetup => self.setup = Some(SetupPage::new(&self.calls)),
            CallAction::SaveApplication => self.save(),
            other => self.select(other),
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Enter if self.setup.is_some() => self.save(),
            Key::Escape if self.setup.is_some() && self.state.link != CallLink::NotConfigured => {
                self.setup = None;
            }
            _ => return Response::Ignored,
        }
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
        let latest = self.calls.revision.get();
        let has_changed = std::mem::replace(&mut self.seen, latest) != latest;
        if has_changed {
            self.state = self.calls.state();
        }
        has_changed
    }
}

fn devices_height(list: &DeviceList) -> f32 {
    LINE + list.devices.iter().map(|_| DEVICE).sum::<f32>() + GAP
}

fn draw_devices(
    ui: &mut Ui<'_, '_, CallAction>,
    rows: &mut Rows,
    list: &DeviceList,
    action: fn(usize) -> CallAction,
) -> Result<()> {
    let title = match action(0) {
        CallAction::SelectInput(_) => "Microphone used",
        _ => "Speaker used",
    };
    ui.note(title, rows.row(LINE), Align::Left)?;
    for (index, device) in list.devices.iter().enumerate() {
        let row = rows.row(DEVICE);
        let name = device.name.as_str();
        let slot = Slot {
            area: row,
            name,
            action: action(index),
        };
        let is_selected = device.id == list.selected;
        ui.choice(slot, is_selected);
        let role = if is_selected {
            TextRole::Strong
        } else {
            TextRole::Label
        };
        let text = Rect::new(row.x + INSET, row.y, row.width - 2.0 * INSET, row.height);
        ui.text(name, text, role)?;
    }
    rows.row(GAP);
    Ok(())
}
