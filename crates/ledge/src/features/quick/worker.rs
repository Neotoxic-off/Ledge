//! Reads and changes the settings away from the interface.

use std::{sync::mpsc::Receiver, thread, time::Duration};

use ledge_core::switch::Switch;
use ledge_win::{
    Error, Result,
    apps::{LaunchTarget, launch},
    brightness::{self, Brightness},
    color_theme::ColorTheme,
    desktop,
    drives::{self, DriveLetter, Ejection},
    night_light,
    power::{self, PowerChoice},
    radios::{self, Wireless},
    wifi::{self, Bond, Network},
};

use super::{
    QuickState, Tile, airplane::Airplane, drives::Leaving, nearby::Nearby, pages::Page,
    scout::Scout,
};
use crate::worker::{Reporter, Wake, wait};

const PERIOD: Duration = Duration::from_secs(1);
/// The panel leaves the screen before Windows takes the picture.
const PANEL_EXIT: Duration = Duration::from_millis(350);

pub enum Request {
    /// The page on the screen, `None` when the panel closes.
    Watch(Option<Page>),
    UseNetwork(Network),
    Eject(DriveLetter),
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
    /// Shows the content of a drive.
    OpenDrive(DriveLetter),
    Snip,
    ShowDesktop,
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<QuickState>, airplane: &Airplane) {
    let mut desk = Desk {
        airplane,
        page: None,
        brightness: None,
        scout: Scout::default(),
    };
    loop {
        // Only a quiet moment is long enough for the lists: a drag must not wait for them.
        let (first, mut reads_lists) = match wait(requests, desk.page.map(|_| PERIOD)) {
            Wake::Request(request) => (Some(request), false),
            Wake::Timeout => (None, true),
            Wake::Closed => return,
        };
        // A drag sends many values, and the screen is slow: only the last one is applied.
        let mut wanted = None;
        for request in first.into_iter().chain(requests.try_iter()) {
            match request {
                Request::Watch(page) => {
                    desk.watch(page);
                    reads_lists = true;
                }
                Request::UseNetwork(network) => use_network(&network),
                Request::Eject(letter) => desk.eject(letter, reporter),
                Request::Run(Command::SetBrightness(value)) => wanted = Some(value),
                Request::Run(command) => apply(command, airplane),
            }
        }
        if let Some(value) = wanted {
            apply(Command::SetBrightness(value), airplane);
            desk.brightness = Some(value);
        }
        if !desk.report(reporter, reads_lists) {
            return;
        }
    }
}

/// What the thread keeps between two requests.
struct Desk<'a> {
    airplane: &'a Airplane,
    /// The page on the screen: `None` while the panel is closed.
    page: Option<Page>,
    brightness: Option<Brightness>,
    scout: Scout,
}

impl Desk<'_> {
    fn watch(&mut self, page: Option<Page>) {
        if self.page.is_none() && page.is_some() {
            self.brightness = brightness::get().ok();
            self.scout.forget_ejections();
        }
        self.page = page;
    }

    /// It can take seconds, so the row first says that it started.
    fn eject(&mut self, letter: DriveLetter, reporter: &Reporter<QuickState>) {
        if !self.scout.mark(letter, Leaving::Asked) {
            return;
        }
        // The end of the loop notices when nobody listens any more.
        let _is_heard = self.report(reporter, false);
        let leaving = match drives::eject(letter) {
            Ok(Ejection::Done) => Leaving::NotAsked,
            Ok(Ejection::InUse) => Leaving::InUse,
            Err(error) => {
                eprintln!("ledge: cannot eject a drive: {error}");
                Leaving::Refused
            }
        };
        self.scout.mark(letter, leaving);
        self.scout.read_drives();
    }

    /// Tells the fast answers first. Returns false when nobody listens any more.
    fn report(&mut self, reporter: &Reporter<QuickState>, reads_lists: bool) -> bool {
        let Some(page) = self.page else {
            return true;
        };
        let state = read(self.brightness, self.airplane);
        let tell = |nearby: &Nearby| {
            reporter.report(QuickState {
                nearby: nearby.clone(),
                ..state.clone()
            })
        };
        let mut is_heard = tell(&self.scout.nearby);
        if reads_lists && is_heard && self.scout.read_lists(page) {
            is_heard = tell(&self.scout.nearby);
        }
        if reads_lists && is_heard && self.scout.read_batteries(page) {
            is_heard = tell(&self.scout.nearby);
        }
        is_heard
    }
}

/// Windows shows its own list when it refuses. The message leaves out the name, which is private.
fn use_network(network: &Network) {
    let outcome = match network.bond {
        Bond::Connected => wifi::disconnect(&network.id),
        Bond::Saved | Bond::Secured | Bond::Open => wifi::connect(&network.id),
    };
    if let Err(error) = or_open(Tile::Radio(Wireless::WiFi), outcome) {
        eprintln!("ledge: cannot open the Wi-Fi settings: {error}");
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
        Command::OpenDrive(letter) => launch(LaunchTarget::File {
            path: &letter.root(),
            arguments: &[],
        }),
        Command::Lock => power::lock(),
        Command::SwitchTheme => ColorTheme::current()?.other().apply(),
        Command::Snip => {
            thread::sleep(PANEL_EXIT);
            desktop::start_snip()
        }
        Command::ShowDesktop => desktop::toggle(),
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
