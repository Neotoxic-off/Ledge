//! The settings used every day: radios, light, power mode, battery.

mod airplane;
mod background;
mod draw;
mod drives;
mod nearby;
mod pages;
#[cfg(test)]
mod pictures;
mod radio_pages;
mod scout;
mod small;
mod tile;
mod view;
mod worker;

use std::{cell::RefCell, path::Path, rc::Rc};

use ledge_core::{settings::QuickTile, switch::Switch};
use ledge_win::{
    brightness::Brightness,
    color_theme::ColorTheme,
    drives::DriveLetter,
    power::{Battery, PowerChoice, PowerMode, PowerSource},
    radios::{RadioPower, Wireless},
    shell::Waker,
    tray::{TrayButton, TrayKey},
    wifi::Network,
};

use super::{
    PanelKind,
    notifications::Notifications,
    outbox::{self, Outbox},
    sound::Sound,
    tray::Tray,
    tray_pins,
};
use crate::{preferences::Preferences, worker::Worker};
use airplane::Airplane;
use background::BackgroundIcon;
use nearby::Nearby;
use pages::Page;
pub use tile::Tile;
pub use view::QuickView;
pub use worker::Command;
use worker::Request;

/// What Windows said last. A field is `None` when the PC has no such thing.
#[derive(Clone, Default, PartialEq)]
pub struct QuickState {
    pub wifi: Option<RadioPower>,
    pub bluetooth: Option<RadioPower>,
    pub brightness: Option<Brightness>,
    /// `None` when Ledge does not know how this version of Windows keeps it.
    pub night_light: Option<Switch>,
    /// `None` when there is nothing to switch.
    pub airplane: Option<Switch>,
    /// The mode that applies now.
    pub mode: Option<PowerMode>,
    /// The mode that the user chose.
    pub power_choice: Option<PowerChoice>,
    pub battery: Option<Battery>,
    /// The colours of Windows and of the apps.
    pub theme: Option<ColorTheme>,
    pub nearby: Nearby,
    /// The "Do not disturb" of Ledge.
    pub is_quiet: bool,
    /// Until Windows answers for the first time.
    pub is_waiting: bool,
}

impl QuickState {
    pub const fn radio(&self, wireless: Wireless) -> Option<RadioPower> {
        match wireless {
            Wireless::WiFi => self.wifi,
            Wireless::Bluetooth => self.bluetooth,
        }
    }

    pub fn battery_text(&self) -> String {
        match self.battery {
            None => String::new(),
            Some(battery) => {
                let source = match battery.source {
                    PowerSource::Mains => "plugged in",
                    PowerSource::Battery => "on battery",
                };
                format!("{}%, {source}", battery.charge.0)
            }
        }
    }
}

/// The other features that the panel shows and changes.
#[derive(Clone)]
pub struct Partners {
    pub sound: Rc<Sound>,
    pub notifications: Rc<Notifications>,
    pub outbox: Rc<Outbox>,
    pub tray: Rc<Tray>,
    pub preferences: Rc<Preferences>,
}

pub struct Quick {
    state: RefCell<QuickState>,
    worker: Worker<Request, QuickState>,
    partners: Partners,
}

impl Quick {
    /// The radios turned off by the airplane mode are kept in `folder`.
    pub fn start(waker: Waker, folder: &Path, partners: Partners) -> Self {
        let resting_radios = folder.join("airplane.json");
        Self {
            state: RefCell::new(QuickState {
                is_waiting: true,
                ..QuickState::default()
            }),
            worker: Worker::start("quick settings", waker, move |requests, reporter| {
                worker::run(requests, reporter, &Airplane::new(resting_radios));
            }),
            partners,
        }
    }

    pub fn poll(&self) {
        if let Some(latest) = self.worker.updates().last() {
            self.state.replace(latest);
        }
    }

    pub fn state(&self) -> QuickState {
        QuickState {
            is_quiet: self.partners.notifications.is_quiet(),
            ..self.state.borrow().clone()
        }
    }

    fn sound(&self) -> &Sound {
        &self.partners.sound
    }

    /// The small tiles that the user chose.
    fn tiles(&self) -> Vec<QuickTile> {
        self.partners.preferences.get().quick_tiles.clone()
    }

    /// The icons that programs put next to the clock.
    fn icons(&self) -> Vec<BackgroundIcon> {
        let (settings, items) = (self.partners.preferences.get(), self.partners.tray.items());
        let pins = tray_pins::pins_or_first(&items, settings.pinned_tray_icons.as_deref());
        let icons = items.iter().map(|item| BackgroundIcon {
            is_pinned: pins.contains(&item.id),
            item: item.clone(),
        });
        icons.collect()
    }

    /// Puts an icon in the bar, or takes it away.
    fn toggle_pin(&self, key: TrayKey) {
        let preferences = &self.partners.preferences;
        let settings = preferences.get();
        let before = settings.pinned_tray_icons.as_deref();
        let pins = tray_pins::toggled(&self.partners.tray.items(), before, key);
        // `None` when the program has just closed.
        if pins.is_some() {
            preferences.change(|changed| changed.pinned_tray_icons = pins);
        }
    }

    fn click_icon(&self, key: TrayKey, button: TrayButton) {
        if let Err(error) = self.partners.tray.click(key, button) {
            eprintln!("ledge: a program does not hear the click on its icon: {error}");
        }
    }

    pub fn open_panel(&self, panel: PanelKind) {
        self.partners.outbox.push(outbox::Request::Open(panel));
    }

    pub fn toggle_quiet(&self) {
        self.partners.notifications.toggle_quiet();
    }

    /// Reads what `page` shows again and again, until there is no page any more.
    fn watch(&self, page: Option<Page>) {
        self.request(Request::Watch(page));
    }

    /// Leaves a connected network, and joins another one.
    fn use_network(&self, network: Network) {
        self.request(Request::UseNetwork(network));
    }

    /// Lets a drive go, unless one of its files is open.
    fn eject(&self, letter: DriveLetter) {
        self.request(Request::Eject(letter));
    }

    pub fn set_brightness(&self, brightness: Brightness) {
        // Shown at once: the screen takes a moment to answer.
        self.state.borrow_mut().brightness = Some(brightness);
        self.request(Request::Run(Command::SetBrightness(brightness)));
    }

    pub fn run(&self, command: Command) {
        self.request(Request::Run(command));
    }

    fn request(&self, request: Request) {
        if !self.worker.send(request) {
            eprintln!("ledge: the quick settings stopped");
        }
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::power::Percent;

    use super::*;

    #[test]
    fn battery_is_told_in_words() {
        let mut state = QuickState::default();
        assert_eq!(state.battery_text(), "");
        state.battery = Some(Battery {
            charge: Percent(82),
            source: PowerSource::Battery,
        });
        assert_eq!(state.battery_text(), "82%, on battery");
    }
}
