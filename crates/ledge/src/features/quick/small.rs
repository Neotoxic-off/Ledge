//! The small tiles: what each one shows and does.

use ledge_core::settings::QuickTile;
use ledge_win::color_theme::ColorTheme;

use super::{Command, QuickState, Tile, view::QuickAction};

const CAST_PAGE: &str = "ms-settings-connectabledevices:devicediscovery";
const ACCESS_PAGE: &str = "ms-settings:easeofaccess";

pub const fn use_of(tile: QuickTile) -> (QuickAction, char) {
    match tile {
        QuickTile::Quiet => switch(Tile::DoNotDisturb),
        QuickTile::NightLight => switch(Tile::NightLight),
        QuickTile::Dark => (QuickAction::Run(Command::SwitchTheme), '\u{E793}'),
        QuickTile::Airplane => switch(Tile::Airplane),
        QuickTile::Capture => (QuickAction::Run(Command::Snip), '\u{E722}'),
        QuickTile::Desktop => (QuickAction::Run(Command::ShowDesktop), '\u{E8FC}'),
        QuickTile::Cast => (QuickAction::Run(Command::Open(CAST_PAGE)), '\u{EC15}'),
        QuickTile::Access => (QuickAction::Run(Command::Open(ACCESS_PAGE)), '\u{E776}'),
    }
}

const fn switch(tile: Tile) -> (QuickAction, char) {
    (QuickAction::Use(tile), tile.icon())
}

pub fn is_on(tile: QuickTile, state: &QuickState) -> bool {
    match use_of(tile).0 {
        QuickAction::Use(switch) => switch.is_on(state),
        QuickAction::Run(Command::SwitchTheme) => state.theme == Some(ColorTheme::Dark),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_has_the_same_name_in_the_settings_and_in_the_panel() {
        for tile in QuickTile::ALL {
            if let QuickAction::Use(switch) = use_of(*tile).0 {
                assert_eq!(tile.label(), switch.name());
            }
        }
    }

    #[test]
    fn only_what_can_be_on_lights_up() {
        let state = QuickState {
            theme: Some(ColorTheme::Dark),
            is_quiet: true,
            ..QuickState::default()
        };
        let lit = QuickTile::ALL.iter().filter(|tile| is_on(**tile, &state));
        let expected = [QuickTile::Quiet, QuickTile::Dark];
        assert_eq!(lit.copied().collect::<Vec<_>>(), expected);
    }
}
