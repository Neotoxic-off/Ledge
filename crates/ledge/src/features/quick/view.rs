//! The quick settings panel: what its controls do.

use std::{mem, rc::Rc, time::Instant};

use ledge_core::spring::{Motion, Purpose, Spring};
use ledge_win::{
    Result,
    brightness::Brightness,
    drives::DriveLetter,
    power::PowerChoice,
    radios::Wireless,
    tray::{TrayButton, TrayKey},
    wifi::Bond,
};

use super::{
    Command, Quick, Tile,
    background::Background,
    draw::{QuickUi, Shown},
    pages::Page,
};
use crate::{
    features::{PanelKind, sound::Channel},
    panel::{PanelSize, Response, View, to_single},
    ui::{Gesture, Point, Scroll},
};

const LIGHT_STEP: f32 = 0.05;
/// The list of Windows, which asks for the password of a network.
const NETWORK_LIST: &str = "ms-availablenetworks:";
/// How far a page comes from, in device-independent pixels.
const SLIDE: f64 = 56.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuickAction {
    Use(Tile),
    /// The choices behind a tile, in the panel when it has them, else in Windows.
    OpenPage(Tile),
    Show(Page),
    /// The position of the device in the list of outputs.
    UseOutput(usize),
    /// The position of the network in its list.
    UseNetwork(usize),
    OpenMixer,
    ChoosePower(PowerChoice),
    PowerSettings,
    Volume,
    Mute,
    Light,
    Run(Command),
    Eject(DriveLetter),
    /// The icon of a program that runs in the background.
    TrayIcon(TrayKey),
    /// Starts or ends the choice of the icons of the bar.
    TogglePinning,
    /// Opens the panel with the ways to leave the PC.
    Power,
}

pub struct QuickView {
    quick: Rc<Quick>,
    shown: Shown,
    /// The keyboard starts again at the top of a page that opens.
    is_new_page: bool,
    /// How far the page still is from its place.
    slide: Spring,
    motion: Motion,
}

impl QuickView {
    pub fn new(quick: Rc<Quick>) -> Self {
        quick.watch(Some(Page::Home));
        // The outputs are read only while somebody looks at them.
        quick.sound().set_watched(true);
        Self {
            shown: Shown {
                state: quick.state(),
                sound: quick.sound().state(),
                tiles: quick.tiles(),
                background: Background {
                    icons: quick.icons(),
                    is_pinning: false,
                },
                page: Page::Home,
                scroll: Scroll::default(),
            },
            quick,
            is_new_page: false,
            slide: Spring::new(0.0, Motion::Off, Instant::now()),
            motion: Motion::Off,
        }
    }

    fn read_again(&mut self) {
        self.shown.state = self.quick.state();
        self.shown.sound = self.quick.sound().state();
        self.shown.tiles = self.quick.tiles();
        self.shown.background.icons = self.quick.icons();
    }

    /// Deeper pages come from the right, and the first one comes back from the left.
    fn show(&mut self, page: Page) -> Response {
        let side = if page == Page::Home { -SLIDE } else { SLIDE };
        let now = Instant::now();
        self.shown.page = page;
        self.shown.scroll = Scroll::default();
        self.quick.watch(Some(page));
        self.is_new_page = true;
        self.slide = Spring::new(side, self.motion, now);
        self.slide.retarget_for(Purpose::Quick, 0.0, now);
        Response::Redraw
    }

    fn use_tile(&mut self, tile: Tile) -> Response {
        if tile == Tile::DoNotDisturb {
            self.quick.toggle_quiet();
            self.read_again();
            return Response::Redraw;
        }
        match tile.command(&self.shown.state) {
            Some(command) => {
                self.quick.run(command);
                Response::Redraw
            }
            None => self.open(tile.page()),
        }
    }

    fn open_page(&mut self, tile: Tile) -> Response {
        match tile {
            Tile::Radio(Wireless::WiFi) => self.show(Page::Wifi),
            Tile::Radio(Wireless::Bluetooth) => self.show(Page::Bluetooth),
            Tile::PowerMode if self.shown.state.power_choice.is_some() => self.show(Page::Power),
            _ => self.open(tile.page()),
        }
    }

    fn use_network(&self, index: usize) -> Response {
        match self.shown.state.nearby.networks.found().get(index) {
            Some(network) if network.bond == Bond::Secured => self.open(NETWORK_LIST),
            Some(network) => {
                self.quick.use_network(network.clone());
                Response::Redraw
            }
            None => Response::Ignored,
        }
    }

    /// The program gets every button, as in the bar.
    fn use_icon(&mut self, key: TrayKey, gesture: Gesture) -> Response {
        let button = match gesture {
            Gesture::Click if self.shown.background.is_pinning => {
                self.quick.toggle_pin(key);
                self.read_again();
                return Response::Redraw;
            }
            Gesture::Click => TrayButton::Left,
            Gesture::MiddleClick => TrayButton::Middle,
            Gesture::RightClick => TrayButton::Right,
            _ => return Response::Ignored,
        };
        self.quick.click_icon(key, button);
        // The panel closes when the program takes the keyboard. Closing it here would give the keyboard to the
        // window before, and the menu of the program would close at once.
        Response::Ignored
    }

    fn open(&self, page: &'static str) -> Response {
        self.quick.run(Command::Open(page));
        Response::Close
    }

    fn open_panel(&self, panel: PanelKind) -> Response {
        self.quick.open_panel(panel);
        Response::Close
    }

    fn run(&self, command: Command) -> Response {
        self.quick.run(command);
        // The panel stays: the user sees the change, and may want to go back.
        if command == Command::SwitchTheme {
            Response::Redraw
        } else {
            Response::Close
        }
    }

    fn click(&mut self, action: QuickAction) -> Response {
        match action {
            QuickAction::Use(tile) => self.use_tile(tile),
            QuickAction::OpenPage(tile) => self.open_page(tile),
            QuickAction::Show(page) => self.show(page),
            QuickAction::UseOutput(index) => {
                if let Some(device) = self.shown.sound.outputs.get(index) {
                    self.quick.sound().use_device(&device.id);
                }
                Response::Redraw
            }
            QuickAction::UseNetwork(index) => self.use_network(index),
            QuickAction::ChoosePower(choice) => {
                self.quick.run(Command::ChoosePower(choice));
                Response::Redraw
            }
            QuickAction::Mute => {
                self.quick.sound().toggle_mute(Channel::Master);
                Response::Redraw
            }
            QuickAction::PowerSettings => self.open(Tile::PowerMode.page()),
            QuickAction::OpenMixer => self.open_panel(PanelKind::Sound),
            QuickAction::Power => self.open_panel(PanelKind::Power),
            QuickAction::Run(command) => self.run(command),
            QuickAction::Eject(letter) => {
                self.quick.eject(letter);
                Response::Redraw
            }
            QuickAction::TogglePinning => {
                let background = &mut self.shown.background;
                background.is_pinning = !background.is_pinning;
                Response::Redraw
            }
            QuickAction::TrayIcon(_) | QuickAction::Volume | QuickAction::Light => {
                Response::Ignored
            }
        }
    }

    fn set_volume(&self, gesture: Gesture) -> Response {
        match gesture {
            Gesture::Slide(value) => self.quick.sound().set_volume(Channel::Master, value),
            Gesture::Step(steps) => self.quick.sound().turn(Channel::Master, steps),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn set_light(&mut self, gesture: Gesture) -> Response {
        let light = self.shown.state.brightness;
        let value = match gesture {
            Gesture::Slide(value) => value,
            Gesture::Step(steps) => steps.mul_add(LIGHT_STEP, light.map_or(0.0, Brightness::value)),
            _ => return Response::Ignored,
        };
        self.quick.set_brightness(Brightness::new(value));
        self.read_again();
        Response::Redraw
    }
}

impl View for QuickView {
    type Action = QuickAction;

    fn name(&self) -> &'static str {
        "Ledge quick settings"
    }

    fn size(&self) -> PanelSize {
        self.shown.size()
    }

    fn draw(&mut self, ui: &mut QuickUi<'_, '_>) -> Result<()> {
        let away = to_single(self.slide.sample(Instant::now()).position);
        if mem::take(&mut self.is_new_page) {
            ui.focus_next();
        }
        let canvas = ui.canvas;
        let shown = &mut self.shown;
        canvas.clipped(shown.size().area(), |canvas| {
            canvas.shifted(away, 0.0, |_| shown.draw(ui))
        })
    }

    fn act(&mut self, action: QuickAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            // The sign of the volume is on its slider: the wheel and a drag still change the volume there.
            (QuickAction::Volume, _) | (QuickAction::Mute, Gesture::Step(_)) => {
                self.set_volume(gesture)
            }
            (QuickAction::Light, _) => self.set_light(gesture),
            (QuickAction::TrayIcon(key), _) => self.use_icon(key, gesture),
            (QuickAction::Use(tile), Gesture::RightClick) => self.open_page(tile),
            (_, Gesture::Click) => self.click(action),
            _ => Response::Ignored,
        }
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.shown.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
    }

    fn is_moving(&self) -> bool {
        !self.slide.is_settled(Instant::now())
    }

    /// The volume can change too, and drawing again costs little.
    fn refresh(&mut self) -> bool {
        self.read_again();
        true
    }
}

impl Drop for QuickView {
    fn drop(&mut self) {
        self.quick.watch(None);
        self.quick.sound().set_watched(false);
    }
}
