//! Reads and changes the settings away from the interface.

use std::{sync::mpsc::Receiver, thread, time::Duration};

use ledge_core::switch::Switch;
use ledge_win::{
    Error, Result,
    apps::{LaunchTarget, launch},
    brightness::{self, Brightness},
    color_theme::ColorTheme,
    desktop, night_light,
    power::{self, PowerChoice},
    radios::{self, Wireless},
};

use super::{QuickState, Tile, airplane::Airplane};
use crate::worker::{Reporter, Wake, wait};

const PERIOD: Duration = Duration::from_secs(1);
/// The panel leaves the screen before Windows takes the picture.
const PANEL_EXIT: Duration = Duration::from_millis(350);

pub enum Request {
    Watch(bool),
    Run(Command),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    ToggleRadio(Wireless),
    ToggleNightLight,
    ToggleAirplane,
    ChoosePower(PowerChoice),
    SetBrightness(Brightness),
    /// Opens a page of the settings of Windows.
    Open(&'static str),
    Lock,
    /// Light or dark, for Windows and the apps.
    SwitchTheme,
    Snip,
    ShowDesktop,
    OpenTaskManager,
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<QuickState>, airplane: &Airplane) {
    let mut is_watched = false;
    let mut brightness = None;
    loop {
        let first = match wait(requests, is_watched.then_some(PERIOD)) {
            Wake::Request(request) => Some(request),
            Wake::Timeout => None,
            Wake::Closed => return,
        };
        // A drag sends many values, and the screen is slow: only the last one is applied.
        let mut wanted = None;
        for request in first.into_iter().chain(requests.try_iter()) {
            match request {
                Request::Watch(is_open) => {
                    is_watched = is_open;
                    if is_open {
                        brightness = brightness::get().ok();
                    }
                }
                Request::Run(Command::SetBrightness(value)) => wanted = Some(value),
                Request::Run(command) => apply(command, airplane),
            }
        }
        if let Some(value) = wanted {
            apply(Command::SetBrightness(value), airplane);
            brightness = Some(value);
        }
        if is_watched && !reporter.report(read(brightness, airplane)) {
            return;
        }
    }
}

fn apply(command: Command, airplane: &Airplane) {
    if let Err(error) = execute(command, airplane) {
        eprintln!("ledge: cannot change a quick setting: {error}");
    }
}

fn execute(command: Command, airplane: &Airplane) -> Result<()> {
    match command {
        Command::ToggleRadio(wireless) => match radios::toggle(wireless) {
            // Only Windows itself may switch it: its page is the next best thing.
            Err(Error::RadioAccess) => launch(LaunchTarget::Link(Tile::Radio(wireless).page())),
            outcome => outcome,
        },
        Command::ToggleNightLight => or_open(Tile::NightLight, night_light::toggle()),
        Command::ToggleAirplane => or_open(Tile::Airplane, airplane.toggle()),
        Command::ChoosePower(choice) => or_open(Tile::PowerMode, power::choose(choice)),
        Command::SetBrightness(value) => brightness::set(value),
        Command::Open(page) => launch(LaunchTarget::Link(page)),
        Command::Lock => power::lock(),
        Command::SwitchTheme => ColorTheme::current()?.other().apply(),
        Command::Snip => {
            thread::sleep(PANEL_EXIT);
            desktop::start_snip()
        }
        Command::ShowDesktop => desktop::toggle(),
        Command::OpenTaskManager => desktop::open_task_manager(),
    }
}

/// Opens the page of Windows when Ledge could not switch the setting itself.
fn or_open(tile: Tile, outcome: Result<()>) -> Result<()> {
    outcome.or_else(|error| {
        eprintln!("ledge: cannot switch {}: {error}", tile.name());
        launch(LaunchTarget::Link(tile.page()))
    })
}

/// A part that does not answer is shown as absent.
fn read(brightness: Option<Brightness>, airplane: &Airplane) -> QuickState {
    QuickState {
        wifi: radios::state(Wireless::WiFi).ok().flatten(),
        bluetooth: radios::state(Wireless::Bluetooth).ok().flatten(),
        brightness,
        night_light: night_light::is_on().ok().map(Switch::from),
        airplane: airplane.state().ok().flatten(),
        mode: power::mode().ok().flatten(),
        power_choice: power::choice().ok(),
        battery: power::battery().ok().flatten(),
        theme: ColorTheme::current().ok(),
        ..QuickState::default()
    }
}
