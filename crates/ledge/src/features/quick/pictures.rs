//! Pictures of the panel, see [`crate::pictures`].

use ledge_core::switch::Switch;
use ledge_win::{
    audio::{AudioDevice, AudioDeviceId, DeviceRole, Level, Mute, Volume},
    brightness::Brightness,
    color_theme::ColorTheme,
    power::PowerChoice,
    radios::RadioPower,
};

use super::{QuickState, draw::Shown, pages::Page};
use crate::{
    features::sound::SoundState,
    pictures::{Outcome, quiet_ui, save, theme},
};

fn shown(page: Page) -> Shown {
    let device = |name: &str, role| AudioDevice {
        id: AudioDeviceId(name.to_owned()),
        name: name.to_owned(),
        role,
    };
    Shown {
        state: QuickState {
            wifi: Some(RadioPower::Off),
            bluetooth: Some(RadioPower::On),
            brightness: Some(Brightness::new(0.7)),
            night_light: Some(Switch::On),
            airplane: Some(Switch::Off),
            power_choice: Some(PowerChoice::Balanced),
            theme: Some(ColorTheme::Dark),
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
    }
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_quick_settings() -> Outcome {
    for (name, page) in [
        ("quick", Page::Home),
        ("quick-sound", Page::Sound),
        ("quick-power", Page::Power),
    ] {
        let shown = shown(page);
        let size = shown.size();
        let area = size.area();
        save(name, (size.width, size.height), |canvas| {
            theme().draw_ground(canvas, area, theme().body_radius)?;
            shown.draw(&mut quiet_ui(canvas, theme()))
        })?;
    }
    Ok(())
}
