//! Pictures of the panel, see [`crate::pictures`].

use ledge_core::switch::Switch;
use ledge_win::{
    audio::{AudioDevice, AudioDeviceId, DeviceRole, Level, Mute, Volume},
    bluetooth::{BluetoothAddress, DeviceKind, Link, PairedDevice},
    brightness::Brightness,
    color_theme::ColorTheme,
    power::{DeviceBattery, Percent, PowerChoice},
    radios::RadioPower,
    wifi::{Bond, Network, NetworkId, Signal},
};

use super::{
    QuickState,
    draw::Shown,
    nearby::{Listing, Nearby},
    pages::Page,
};
use crate::{
    features::sound::SoundState,
    pictures::{Outcome, quiet_ui, save, theme},
    ui::Scroll,
};

fn nearby() -> Nearby {
    let network = |name: &str, signal, bond| Network {
        name: name.to_owned(),
        signal,
        bond,
        id: NetworkId::default(),
    };
    let device = |name: &str, kind, link, address| PairedDevice {
        name: name.to_owned(),
        kind,
        link,
        address: BluetoothAddress(address),
    };
    Nearby {
        network: Some("Harbour".to_owned()),
        networks: Listing::Found(vec![
            network("Harbour", Signal::Strong, Bond::Connected),
            network("Bakery upstairs", Signal::Good, Bond::Saved),
            network(
                "A network with a name far too long for its row",
                Signal::Good,
                Bond::Secured,
            ),
            network("Lighthouse", Signal::Fair, Bond::Secured),
            network("Attic", Signal::Weak, Bond::Open),
        ]),
        devices: Listing::Found(vec![
            device("Travel buds", DeviceKind::Headphones, Link::Connected, 1),
            device("Desk mouse", DeviceKind::Mouse, Link::Connected, 2),
            device("Old keyboard", DeviceKind::Keyboard, Link::Paired, 3),
            device("Pocket phone", DeviceKind::Phone, Link::Paired, 4),
            device("Game pad", DeviceKind::Controller, Link::Paired, 5),
            device("Kitchen radio", DeviceKind::Other, Link::Paired, 6),
        ]),
        batteries: vec![DeviceBattery {
            name: "Desk mouse".to_owned(),
            charge: Percent(80),
            address: BluetoothAddress(2),
        }],
    }
}

fn shown(page: Page) -> Shown {
    let device = |name: &str, role| AudioDevice {
        id: AudioDeviceId(name.to_owned()),
        name: name.to_owned(),
        role,
    };
    Shown {
        state: QuickState {
            wifi: Some(RadioPower::On),
            bluetooth: Some(RadioPower::On),
            brightness: Some(Brightness::new(0.7)),
            night_light: Some(Switch::On),
            airplane: Some(Switch::Off),
            power_choice: Some(PowerChoice::Balanced),
            theme: Some(ColorTheme::Dark),
            nearby: nearby(),
            ..QuickState::default()
        },
        sound: SoundState {
            master: Some(Level {
                volume: Volume::new(0.42),
                mute: Mute::Audible,
            }),
            outputs: vec![
                device("Headphones", DeviceRole::Default),
                device("Speakers of the screen", DeviceRole::Other),
            ],
            ..SoundState::default()
        },
        page,
        scroll: Scroll::default(),
    }
}

fn save_shown(name: &str, mut shown: Shown) -> Outcome {
    let size = shown.size();
    save(name, (size.width, size.height), |canvas| {
        theme().draw_ground(canvas, size.area(), theme().body_radius)?;
        shown.draw(&mut quiet_ui(canvas, theme()))
    })
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_quick_settings() -> Outcome {
    for (name, page) in [
        ("quick", Page::Home),
        ("quick-sound", Page::Sound),
        ("quick-power", Page::Power),
        ("quick-wifi", Page::Wifi),
        ("quick-bluetooth", Page::Bluetooth),
    ] {
        save_shown(name, shown(page))?;
    }
    let mut refused = shown(Page::Wifi);
    refused.state.nearby.networks = Listing::Refused;
    save_shown("quick-wifi-refused", refused)?;
    let mut end = shown(Page::Bluetooth);
    // Farther than the end: the drawing brings the list back to its last row.
    end.scroll.fit(0.0, 1000.0);
    end.scroll.turn(-100.0);
    save_shown("quick-bluetooth-end", end)
}
