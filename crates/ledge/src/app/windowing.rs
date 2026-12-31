//! What the application does with the windows of other programs.

use anyhow::Context;
use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::keyboard::StartKey;

use super::{App, bar_theme};
use crate::{
    bar::PillKind,
    features::PanelKind,
    shortcuts::{Abilities, Command, Tiles, command_for},
};

impl App {
    /// Does what the user asked with the keyboard. A failure does not stop the next commands.
    pub(super) fn run_commands(&mut self) {
        let settings = self.preferences.get();
        let of_scripts = self.commands.take();
        let of_scripts = of_scripts.filter_map(|action| command_for(action, &settings));
        let commands: Vec<Command> = self
            .shortcuts
            .take()
            .into_iter()
            .chain(of_scripts)
            .collect();
        for command in commands {
            if let Err(error) = self.run_command(command) {
                eprintln!("ledge: {error:#}");
            }
        }
    }

    fn run_command(&mut self, command: Command) -> anyhow::Result<()> {
        match command {
            Command::Panel(PanelKind::PillMenu) => self.open_pill_menu(PillKind::Apps)?,
            Command::Panel(kind) => self.toggle_panel(kind, pill_of(kind))?,
            Command::Tile(command) => self.features.windows.tiling.run(command),
            Command::Desktop(command) => self.features.desktops.obey(command)?,
            Command::Window(command) => self.features.windows.run(command)?,
            Command::Bar => {
                if let Some(bar) = &mut self.bar {
                    bar.take_keyboard();
                }
            }
            Command::Space(number) => {
                // An empty space asks to be filled.
                if !self.features.spaces.open_number(number) {
                    self.toggle_panel(PanelKind::Spaces, PillKind::Status)?;
                }
            }
            Command::RestoreSession => self.features.session.restore_all(),
            Command::Switch(key) => self.switcher.press(key).context("cannot switch window")?,
        }
        Ok(())
    }

    /// Takes the keys that the settings and the open windows call for.
    pub(super) fn follow_shortcuts(&mut self) {
        let settings = self.preferences.get();
        let abilities = Abilities {
            start_key: match settings.feature(Feature::Search) {
                Switch::On => StartKey::Ledge,
                Switch::Off => StartKey::Windows,
            },
            tiles: if self.features.windows.tiling.has_tiles() {
                Tiles::Present
            } else {
                Tiles::Absent
            },
        };
        self.shortcuts.follow(&settings, abilities);
    }

    /// Moves the neighbours of a resized window, marks the place under a dragged one and draws the tabs. Returns true while the user
    /// drags one.
    pub(super) fn follow_drag(&mut self) -> bool {
        self.features.windows.tiling.follow_resize();
        if let Err(error) = self.mark_drop_zone() {
            eprintln!("ledge: cannot mark the place of a window: {error}");
        }
        if let Err(error) = self.show_tabs() {
            eprintln!("ledge: cannot show the tabs of a group: {error}");
        }
        self.features.windows.tiling.is_dragging()
    }

    /// The mark appears and leaves at once, so there is no motion to reduce.
    fn mark_drop_zone(&mut self) -> ledge_win::Result<()> {
        let tiling = &self.features.windows.tiling;
        let Some(zone) = tiling.dragged_zone().or_else(|| tiling.chosen_zone()) else {
            self.drop_zone.clear();
            return Ok(());
        };
        let theme = bar_theme(&self.preferences.get().look, self.ease);
        self.drop_zone.follow(&self.compositor, zone, theme)
    }

    fn show_tabs(&mut self) -> ledge_win::Result<()> {
        let strips = self.features.windows.tiling.tab_strips();
        if strips.is_empty() && self.tab_strips.is_empty() {
            return Ok(());
        }
        let theme = bar_theme(&self.preferences.get().look, self.ease);
        let look = (theme, &*self.features.icons);
        self.tab_strips.follow(&self.compositor, strips, look)
    }
}

/// The pill from which a panel grows when it was not opened by a click on the bar.
pub(super) const fn pill_of(panel: PanelKind) -> PillKind {
    match panel {
        PanelKind::Calendar
        | PanelKind::Clock
        | PanelKind::Notifications
        | PanelKind::Timer
        | PanelKind::YourDay => PillKind::Clock,
        PanelKind::Disks => PillKind::Disk,
        PanelKind::Graphics => PillKind::Graphics,
        PanelKind::Memory => PillKind::Memory,
        PanelKind::Music => PillKind::Music,
        PanelKind::Network => PillKind::Network,
        PanelKind::Processor => PillKind::Processor,
        PanelKind::Start
        | PanelKind::Search
        | PanelKind::Notes
        | PanelKind::Calculator
        | PanelKind::AiUsage
        | PanelKind::Look
        | PanelKind::Settings => PillKind::Apps,
        _ => PillKind::Status,
    }
}
