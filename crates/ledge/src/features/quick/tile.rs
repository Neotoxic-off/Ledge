//! One setting: its name, its sign, its state in words and its page in the settings of Windows.

use ledge_core::switch::Switch;
use ledge_win::{
    power::{PowerChoice, PowerMode},
    radios::{RadioPower, Wireless},
};

use super::{Command, QuickState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Radio(Wireless),
    NightLight,
    Airplane,
    PowerMode,
    DoNotDisturb,
}

impl Tile {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Radio(Wireless::WiFi) => "Wi-Fi",
            Self::Radio(Wireless::Bluetooth) => "Bluetooth",
            Self::NightLight => "Night light",
            Self::Airplane => "Airplane",
            Self::PowerMode => "Power mode",
            Self::DoNotDisturb => "Quiet",
        }
    }

    pub const fn icon(self) -> char {
        match self {
            Self::Radio(Wireless::WiFi) => '\u{E701}',
            Self::Radio(Wireless::Bluetooth) => '\u{E702}',
            Self::NightLight => '\u{E708}',
            Self::Airplane => '\u{E709}',
            Self::PowerMode => '\u{EC4A}',
            Self::DoNotDisturb => '\u{E7ED}',
        }
    }

    pub const fn page(self) -> &'static str {
        match self {
            Self::Radio(Wireless::WiFi) => "ms-settings:network-wifi",
            Self::Radio(Wireless::Bluetooth) => "ms-settings:bluetooth",
            Self::NightLight => "ms-settings:nightlight",
            Self::Airplane => "ms-settings:network-airplanemode",
            Self::PowerMode => "ms-settings:powersleep",
            Self::DoNotDisturb => "ms-settings:notifications",
        }
    }

    pub fn state(self, state: &QuickState) -> &str {
        match self {
            Self::Radio(_) | Self::NightLight | Self::Airplane | Self::PowerMode
                if state.is_waiting =>
            {
                "Checking"
            }
            Self::Radio(wireless) => {
                let power = state.radio(wireless);
                let connected = state.nearby.connected(wireless);
                connected
                    .filter(|_| power == Some(RadioPower::On))
                    .unwrap_or_else(|| radio_words(power))
            }
            Self::NightLight => switch_words(state.night_light),
            Self::Airplane => switch_words(state.airplane),
            Self::PowerMode => power_words(state),
            Self::DoNotDisturb if state.is_quiet => "Only counted",
            Self::DoNotDisturb => "Off",
        }
    }

    /// What a click changes in Windows. A tile without a command opens its page.
    pub fn command(self, state: &QuickState) -> Option<Command> {
        match self {
            Self::Radio(wireless) => {
                let power = state.radio(wireless);
                matches!(power, Some(RadioPower::On | RadioPower::Off))
                    .then_some(Command::ToggleRadio(wireless))
            }
            Self::NightLight => state.night_light.map(|_| Command::ToggleNightLight),
            Self::Airplane => state.airplane.map(|_| Command::ToggleAirplane),
            // The energy saver decides alone: a choice would change nothing that can be seen.
            Self::PowerMode if state.mode == Some(PowerMode::BatterySaver) => None,
            Self::PowerMode => state
                .power_choice
                .map(|choice| Command::ChoosePower(choice.next())),
            Self::DoNotDisturb => None,
        }
    }

    pub fn is_on(self, state: &QuickState) -> bool {
        match self {
            Self::Radio(wireless) => state.radio(wireless) == Some(RadioPower::On),
            Self::DoNotDisturb => state.is_quiet,
            Self::NightLight => state.night_light == Some(Switch::On),
            Self::Airplane => state.airplane == Some(Switch::On),
            Self::PowerMode => false,
        }
    }
}

const fn radio_words(power: Option<RadioPower>) -> &'static str {
    match power {
        Some(RadioPower::On) => "On",
        Some(RadioPower::Off) => "Off",
        Some(RadioPower::Locked) => "Locked by the PC",
        None => "Not on this PC",
    }
}

const fn switch_words(switch: Option<Switch>) -> &'static str {
    match switch {
        Some(Switch::On) => "On",
        Some(Switch::Off) => "Off",
        None => "Open settings",
    }
}

pub const fn choice_words(choice: PowerChoice) -> &'static str {
    match choice {
        PowerChoice::BestEfficiency => "Best efficiency",
        PowerChoice::Balanced => "Balanced",
        PowerChoice::BestPerformance => "Best performance",
    }
}

/// The choice of the user: games and programs change the mode that applies for a moment.
fn power_words(state: &QuickState) -> &'static str {
    match (state.mode, state.power_choice) {
        (Some(PowerMode::BatterySaver), _) => mode_words(PowerMode::BatterySaver),
        (_, Some(choice)) => choice_words(choice),
        (mode, None) => mode.map_or("Open settings", mode_words),
    }
}

const fn mode_words(mode: PowerMode) -> &'static str {
    match mode {
        PowerMode::BatterySaver => "Energy saver",
        PowerMode::BetterBattery => "Better battery",
        PowerMode::Balanced => "Balanced",
        PowerMode::HighPerformance => "Better performance",
        PowerMode::BestPerformance => "Best performance",
        PowerMode::Game => "Game mode",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_free_radio_is_switched() {
        let state = QuickState {
            wifi: Some(RadioPower::On),
            bluetooth: Some(RadioPower::Locked),
            ..QuickState::default()
        };
        let [wifi, bluetooth] = [Wireless::WiFi, Wireless::Bluetooth].map(Tile::Radio);
        let toggle = Command::ToggleRadio(Wireless::WiFi);
        assert_eq!(wifi.command(&state), Some(toggle));
        assert_eq!((wifi.state(&state), wifi.is_on(&state)), ("On", true));
        assert_eq!(bluetooth.command(&state), None);
        assert_eq!(bluetooth.state(&state), "Locked by the PC");
    }

    #[test]
    fn a_radio_that_is_on_shows_the_name_of_its_connection() {
        let mut state = QuickState {
            wifi: Some(RadioPower::On),
            ..QuickState::default()
        };
        state.nearby.network = Some("Harbour".to_owned());
        let wifi = Tile::Radio(Wireless::WiFi);
        assert_eq!(wifi.state(&state), "Harbour");
        state.wifi = Some(RadioPower::Off);
        assert_eq!(wifi.state(&state), "Off");
    }

    #[test]
    fn a_setting_that_ledge_cannot_switch_opens_its_page() {
        let state = QuickState::default();
        for tile in [Tile::NightLight, Tile::Airplane, Tile::PowerMode] {
            assert_eq!(tile.command(&state), None);
            assert_eq!(tile.state(&state), "Open settings");
        }
    }

    #[test]
    fn nothing_is_said_to_be_missing_before_windows_answers() {
        let state = QuickState {
            is_waiting: true,
            ..QuickState::default()
        };
        assert_eq!(Tile::Radio(Wireless::WiFi).state(&state), "Checking");
        assert_eq!(Tile::DoNotDisturb.state(&state), "Off");
    }

    #[test]
    fn night_light_and_airplane_show_their_state() {
        let state = QuickState {
            night_light: Some(Switch::On),
            airplane: Some(Switch::Off),
            ..QuickState::default()
        };
        let night = Tile::NightLight;
        assert_eq!((night.state(&state), night.is_on(&state)), ("On", true));
        assert_eq!(night.command(&state), Some(Command::ToggleNightLight));
        assert_eq!(Tile::Airplane.state(&state), "Off");
        assert_eq!(
            Tile::Airplane.command(&state),
            Some(Command::ToggleAirplane)
        );
    }

    #[test]
    fn a_click_chooses_the_next_power_mode_unless_energy_is_saved() {
        let mut state = QuickState {
            mode: Some(PowerMode::Game),
            power_choice: Some(PowerChoice::Balanced),
            ..QuickState::default()
        };
        let next = Command::ChoosePower(PowerChoice::BestPerformance);
        assert_eq!(Tile::PowerMode.state(&state), "Balanced");
        assert_eq!(Tile::PowerMode.command(&state), Some(next));
        state.mode = Some(PowerMode::BatterySaver);
        assert_eq!(Tile::PowerMode.state(&state), "Energy saver");
        assert_eq!(Tile::PowerMode.command(&state), None);
    }
}
