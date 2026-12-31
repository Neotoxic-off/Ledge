//! The networks and the devices around the PC, and what the panel says of them.

use ledge_core::text::{CharLimit, sanitize};
use ledge_win::{
    Error, Result,
    bluetooth::{BluetoothAddress, DeviceKind, Link, PairedDevice},
    power::DeviceBattery,
    radios::{RadioPower, Wireless},
    wifi::{Bond, Network, Signal},
};

use super::{QuickState, drives::DriveRow};

pub const NAME_LIMIT: CharLimit = CharLimit(64);
const WIFI_PAGE: &str = "ms-settings:network-wifi";
const BLUETOOTH_PAGE: &str = "ms-settings:bluetooth";

/// What Windows answered when it was asked for a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Listing<T> {
    /// Nobody asked yet.
    #[default]
    Waiting,
    Found(Vec<T>),
    /// The PC has no such radio.
    Missing,
    /// The user must allow it first.
    Refused,
    Failed,
}

impl<T> Listing<T> {
    pub fn found(&self) -> &[T] {
        match self {
            Self::Found(list) => list,
            _ => &[],
        }
    }
}

impl<T> From<Result<Vec<T>>> for Listing<T> {
    fn from(outcome: Result<Vec<T>>) -> Self {
        match outcome {
            Ok(list) => Self::Found(list),
            Err(Error::NoRadio) => Self::Missing,
            Err(Error::WifiAccess) => Self::Refused,
            Err(_) => Self::Failed,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Nearby {
    /// The name of the connected network.
    pub network: Option<String>,
    /// Read only while its page is open.
    pub networks: Listing<Network>,
    pub devices: Listing<PairedDevice>,
    /// Read only while the page of the devices is open.
    pub batteries: Vec<DeviceBattery>,
    /// Those that can be taken away.
    pub drives: Vec<DriveRow>,
}

impl Nearby {
    /// The name of the network or of the device at the other end.
    pub fn connected(&self, wireless: Wireless) -> Option<&str> {
        match wireless {
            Wireless::WiFi => self.network.as_deref(),
            Wireless::Bluetooth => self.device(),
        }
    }

    /// The first of the connected devices.
    fn device(&self) -> Option<&str> {
        let first = self.devices.found().first();
        first
            .filter(|device| device.link == Link::Connected)
            .map(|device| device.name.as_str())
    }

    pub fn device_words(&self, device: &PairedDevice) -> String {
        match (device.link, self.charge(device.address)) {
            (Link::Paired, _) => "Paired".to_owned(),
            (Link::Connected, None) => "Connected".to_owned(),
            (Link::Connected, Some(charge)) => format!("Connected, {charge}% battery"),
        }
    }

    fn charge(&self, address: BluetoothAddress) -> Option<u8> {
        let mut batteries = self.batteries.iter();
        batteries
            .find(|battery| battery.address == address)
            .map(|battery| battery.charge.0)
    }
}

/// What a page says in place of its list, and the page of Windows behind its button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    pub sentence: Option<&'static str>,
    pub button: &'static str,
    pub page: &'static str,
}

impl Notice {
    const fn new(sentence: &'static str, button: &'static str, page: &'static str) -> Self {
        Self {
            sentence: Some(sentence),
            button,
            page,
        }
    }
}

pub fn wifi_notice(state: &QuickState) -> Notice {
    let settings = |sentence| Notice::new(sentence, "Wi-Fi settings", WIFI_PAGE);
    match (state.wifi, &state.nearby.networks) {
        (Some(RadioPower::Off), _) => settings("Wi-Fi is off."),
        (Some(RadioPower::Locked), _) => settings("Wi-Fi is locked by the PC."),
        (_, Listing::Waiting) => settings("Looking for networks."),
        (_, Listing::Found(list)) if list.is_empty() => settings("No network in range."),
        (_, Listing::Found(_)) => Notice {
            sentence: None,
            ..settings("")
        },
        (_, Listing::Refused) => Notice::new(
            "Windows shows the networks only to apps that may know your location.",
            "Location settings",
            "ms-settings:privacy-location",
        ),
        (_, Listing::Missing) => Notice::new(
            "This PC has no Wi-Fi adapter.",
            "Network settings",
            "ms-settings:network",
        ),
        (_, Listing::Failed) => settings("Windows does not list the networks."),
    }
}

pub fn bluetooth_notice(state: &QuickState) -> Notice {
    let settings = |sentence| Notice::new(sentence, "Bluetooth settings", BLUETOOTH_PAGE);
    let add = |sentence| Notice {
        sentence,
        button: "Add a device",
        page: BLUETOOTH_PAGE,
    };
    match (state.bluetooth, &state.nearby.devices) {
        (Some(RadioPower::Off), _) => settings("Bluetooth is off."),
        (Some(RadioPower::Locked), _) => settings("Bluetooth is locked by the PC."),
        (_, Listing::Waiting) => settings("Looking for devices."),
        (None, _) | (_, Listing::Missing) => settings("This PC has no Bluetooth."),
        (_, Listing::Found(list)) if list.is_empty() => add(Some("No device is paired yet.")),
        (_, Listing::Found(_)) => add(None),
        (_, Listing::Refused | Listing::Failed) => settings("Windows does not list the devices."),
    }
}

pub const fn bond_words(bond: Bond) -> &'static str {
    match bond {
        Bond::Connected => "Connected",
        Bond::Saved => "Saved",
        Bond::Secured => "Secured",
        Bond::Open => "Open",
    }
}

/// One arc more for each bar.
pub const fn signal_sign(signal: Signal) -> char {
    match signal {
        Signal::Weak => '\u{E872}',
        Signal::Fair => '\u{E873}',
        Signal::Good => '\u{E874}',
        Signal::Strong => '\u{E701}',
    }
}

pub const fn device_sign(kind: DeviceKind) -> char {
    match kind {
        DeviceKind::Headphones => '\u{E7F6}',
        DeviceKind::Mouse => '\u{E962}',
        DeviceKind::Keyboard => '\u{E765}',
        DeviceKind::Phone => '\u{E8EA}',
        DeviceKind::Controller => '\u{E7FC}',
        DeviceKind::Other => '\u{E702}',
    }
}

/// The name of a network or a device is chosen by a stranger.
pub fn shown_name(name: &str) -> String {
    let name = sanitize(name, NAME_LIMIT);
    if name.is_empty() {
        "No name".to_owned()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::{power::Percent, wifi::NetworkId};

    use super::*;

    fn device(name: &str, link: Link, address: u64) -> PairedDevice {
        PairedDevice {
            name: name.to_owned(),
            kind: DeviceKind::Other,
            link,
            address: BluetoothAddress(address),
        }
    }

    fn state(wifi: Option<RadioPower>, networks: Listing<Network>) -> QuickState {
        QuickState {
            wifi,
            nearby: Nearby {
                networks,
                ..Nearby::default()
            },
            ..QuickState::default()
        }
    }

    #[test]
    fn only_a_connected_device_gives_its_name_to_the_tile() {
        let mut nearby = Nearby {
            devices: Listing::Found(vec![device("Desk mouse", Link::Paired, 1)]),
            ..Nearby::default()
        };
        assert_eq!(nearby.device(), None);
        nearby.devices = Listing::Found(vec![device("Travel buds", Link::Connected, 2)]);
        assert_eq!(nearby.device(), Some("Travel buds"));
    }

    #[test]
    fn a_battery_belongs_to_the_connected_device_with_its_address() {
        let nearby = Nearby {
            batteries: vec![DeviceBattery {
                name: "Desk mouse".to_owned(),
                charge: Percent(80),
                address: BluetoothAddress(1),
            }],
            ..Nearby::default()
        };
        let words = |link, address| nearby.device_words(&device("Desk mouse", link, address));
        assert_eq!(words(Link::Connected, 1), "Connected, 80% battery");
        assert_eq!(words(Link::Connected, 2), "Connected");
        assert_eq!(words(Link::Paired, 1), "Paired");
    }

    #[test]
    fn a_refused_list_leads_to_the_location_settings() {
        let refused = Listing::from(Err(Error::WifiAccess));
        let notice = wifi_notice(&state(Some(RadioPower::On), refused));
        assert!(notice.sentence.is_some());
        assert_eq!(notice.page, "ms-settings:privacy-location");
    }

    #[test]
    fn a_radio_that_is_off_hides_the_last_list() {
        let network = Network {
            name: "Harbour".to_owned(),
            signal: Signal::Good,
            bond: Bond::Saved,
            id: NetworkId::default(),
        };
        let mut off = state(Some(RadioPower::Off), Listing::Found(vec![network]));
        assert_eq!(wifi_notice(&off).sentence, Some("Wi-Fi is off."));
        off.wifi = Some(RadioPower::On);
        assert_eq!(wifi_notice(&off).sentence, None);
    }

    #[test]
    fn a_pc_without_bluetooth_says_so() {
        let mut state = QuickState::default();
        state.nearby.devices = Listing::Found(Vec::new());
        let missing = Some("This PC has no Bluetooth.");
        assert_eq!(bluetooth_notice(&state).sentence, missing);
        state.bluetooth = Some(RadioPower::On);
        assert_eq!(bluetooth_notice(&state).button, "Add a device");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(shown_name("Har\u{202E}bour\n"), "Harbour");
        assert_eq!(shown_name(" \u{200B}"), "No name");
    }
}
