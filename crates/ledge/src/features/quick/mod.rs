//! The settings used every day: radios, light, power mode, battery.

mod airplane;
mod draw;
mod pages;
#[cfg(test)]
mod pictures;
mod tile;
mod view;
mod worker;

use std::{cell::RefCell, path::Path, rc::Rc};

use ledge_core::switch::Switch;
use ledge_win::{
    brightness::Brightness,
    color_theme::ColorTheme,
    power::{Battery, PowerChoice, PowerMode, PowerSource},
    radios::{RadioPower, Wireless},
    shell::Waker,
};

use super::{
    PanelKind,
    notifications::Notifications,
    outbox::{self, Outbox},
    sound::Sound,
};
use crate::worker::Worker;
use airplane::Airplane;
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

pub struct Quick {
    state: RefCell<QuickState>,
    worker: Worker<Request, QuickState>,
    pub sound: Rc<Sound>,
    notifications: Rc<Notifications>,
    outbox: Rc<Outbox>,
}

impl Quick {
    /// The radios turned off by the airplane mode are kept in `folder`.
    pub fn start(
        waker: Waker,
        folder: &Path,
        sound: &Rc<Sound>,
        notifications: &Rc<Notifications>,
        outbox: &Rc<Outbox>,
    ) -> Self {
        let resting_radios = folder.join("airplane.json");
        Self {
            state: RefCell::new(QuickState {
                is_waiting: true,
                ..QuickState::default()
            }),
            worker: Worker::start("quick settings", waker, move |requests, reporter| {
                worker::run(requests, reporter, &Airplane::new(resting_radios));
            }),
            sound: Rc::clone(sound),
            notifications: Rc::clone(notifications),
            outbox: Rc::clone(outbox),
        }
    }

    pub fn poll(&self) {
        if let Some(latest) = self.worker.updates().last() {
            self.state.replace(latest);
        }
    }

    pub fn state(&self) -> QuickState {
        QuickState {
            is_quiet: self.notifications.is_quiet(),
            ..self.state.borrow().clone()
        }
    }

    pub fn open_panel(&self, panel: PanelKind) {
        self.outbox.push(outbox::Request::Open(panel));
    }

    pub fn toggle_quiet(&self) {
        self.notifications.toggle_quiet();
    }

    /// Reads the state again and again while the panel is open.
    pub fn set_watched(&self, is_watched: bool) {
        self.request(Request::Watch(is_watched));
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
