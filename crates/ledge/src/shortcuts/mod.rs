//! The keyboard shortcuts that work in every program.
//!
//! The keyboard thread only posts what the user asked for; the interface acts on it.

mod actions;

use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

use ledge_core::{
    settings::{AltTabStyle, Feature, Settings},
    shortcuts::{Action, Modifiers, Shortcut},
    spaces::SpaceNumber,
};
use ledge_win::{
    keyboard::{
        self, AltTab, Combination, Interception, Key, KeyboardEvent, KeyboardHook, StartKey,
    },
    shell::Waker,
};

use actions::{command_of, feature_of};

use crate::features::{DesktopCommand, PanelKind, TileCommand, WindowCommand};

/// Windows removes a slow hook without a word, so it is installed again at this pace.
const RENEWAL: Duration = Duration::from_secs(30);

/// What the user asked for with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Panel(PanelKind),
    /// Gives the keyboard to the bar.
    Bar,
    Space(SpaceNumber),
    RestoreSession,
    Tile(TileCommand),
    Desktop(DesktopCommand),
    Window(WindowCommand),
    Switch(SwitchKey),
}

/// The keys of Alt+Tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchKey {
    Step(keyboard::Direction),
    Done,
    Cancelled,
}

/// What an action does. `None` while its feature is off.
pub fn command_for(action: Action, settings: &Settings) -> Option<Command> {
    is_on(action, settings).then(|| command_of(action))?
}

fn is_on(action: Action, settings: &Settings) -> bool {
    feature_of(action).is_none_or(|feature| settings.feature(feature).is_on())
}

/// What Ledge can do now, besides the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abilities {
    pub start_key: StartKey,
    pub tiles: Tiles,
}

/// Whether windows share a screen. Their arrow keys belong to the programs otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tiles {
    Present,
    Absent,
}

pub struct Shortcuts {
    hook: Option<KeyboardHook>,
    /// What the hook was asked to take.
    wanted: Option<Wanted>,
    renewed: Instant,
    sender: Sender<KeyboardEvent>,
    events: Receiver<KeyboardEvent>,
    waker: Waker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    actions: Vec<(Combination, Action)>,
    alt_tab: AltTab,
    start_key: StartKey,
}

impl Shortcuts {
    pub fn new(waker: Waker) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            hook: None,
            wanted: None,
            renewed: Instant::now(),
            sender,
            events,
            waker,
        }
    }

    /// Installs the hook again when what it must take has changed.
    pub fn follow(&mut self, settings: &Settings, abilities: Abilities) {
        let wanted = Wanted::new(settings, abilities);
        if self.wanted.as_ref() != Some(&wanted) {
            self.wanted = Some(wanted);
            self.install();
        }
    }

    /// Called at each heartbeat.
    pub fn keep_alive(&mut self) {
        if let Some(hook) = &self.hook {
            hook.keep_alive();
        }
        if self.renewed.elapsed() < RENEWAL {
            return;
        }
        self.renewed = Instant::now();
        match &self.hook {
            Some(hook) => hook.renew(),
            None => self.install(),
        }
    }

    /// What the user asked for since the last call.
    pub fn take(&self) -> Vec<Command> {
        self.events
            .try_iter()
            .filter_map(|event| self.command(event))
            .collect()
    }

    fn install(&mut self) {
        // The old hook leaves first: two hooks would report the same key twice.
        self.hook = None;
        let Some(wanted) = &self.wanted else {
            return;
        };
        let interception = Interception {
            combinations: wanted.actions.iter().map(|(keys, _)| *keys).collect(),
            alt_tab: wanted.alt_tab,
            start_key: wanted.start_key,
        };
        let (sender, waker) = (self.sender.clone(), self.waker);
        let installed = KeyboardHook::install(interception, move |event| {
            if sender.send(event).is_ok() {
                waker.wake();
            }
        });
        self.hook = installed
            .inspect_err(|error| eprintln!("ledge: the shortcuts do not work: {error}"))
            .ok();
    }

    fn command(&self, event: KeyboardEvent) -> Option<Command> {
        let command = match event {
            KeyboardEvent::Pressed(keys) => {
                let actions = &self.wanted.as_ref()?.actions;
                let (_, action) = actions.iter().find(|(taken, _)| *taken == keys)?;
                return command_of(*action);
            }
            KeyboardEvent::SwitchStep(direction) => Command::Switch(SwitchKey::Step(direction)),
            KeyboardEvent::SwitchDone => Command::Switch(SwitchKey::Done),
            KeyboardEvent::SwitchCancelled => Command::Switch(SwitchKey::Cancelled),
            KeyboardEvent::StartPressed => Command::Panel(PanelKind::Start),
        };
        Some(command)
    }
}

impl Wanted {
    fn new(settings: &Settings, abilities: Abilities) -> Self {
        let is_useful = |action| {
            abilities.tiles == Tiles::Present
                || !matches!(
                    command_of(action),
                    Some(Command::Tile(TileCommand::Step(_)))
                )
        };
        Self {
            actions: settings
                .shortcuts
                .assigned()
                .filter(|(action, _)| is_on(*action, settings) && is_useful(*action))
                .map(|(action, shortcut)| (combination(shortcut), action))
                .collect(),
            alt_tab: match settings.alt_tab {
                AltTabStyle::Windows => AltTab::Windows,
                _ => AltTab::Ledge,
            },
            start_key: if settings.feature(Feature::Search).is_on() {
                abilities.start_key
            } else {
                StartKey::Windows
            },
        }
    }
}

fn combination(shortcut: Shortcut) -> Combination {
    let modifiers = [
        (Modifiers::WIN, keyboard::Modifiers::WINDOWS),
        (Modifiers::CTRL, keyboard::Modifiers::CONTROL),
        (Modifiers::ALT, keyboard::Modifiers::ALT),
        (Modifiers::SHIFT, keyboard::Modifiers::SHIFT),
    ]
    .into_iter()
    .filter(|(modifier, _)| shortcut.modifiers().contains(*modifier))
    .fold(keyboard::Modifiers::NONE, |held, (_, key)| held | key);
    Combination {
        modifiers,
        key: Key::from_virtual_key(shortcut.key().virtual_key()),
    }
}

#[cfg(test)]
mod tests {
    use ledge_core::switch::Switch;

    use super::*;

    const NOTHING: Abilities = Abilities {
        start_key: StartKey::Windows,
        tiles: Tiles::Absent,
    };

    fn has(wanted: &Wanted, action: Action) -> bool {
        wanted.actions.iter().any(|(_, taken)| *taken == action)
    }

    #[test]
    fn every_action_leads_somewhere() {
        for &action in Action::ALL {
            assert!(command_of(action).is_some(), "{action:?}");
        }
    }

    #[test]
    fn a_shortcut_becomes_the_same_keys_for_windows() {
        let keys = Action::Tile.default_shortcut().map(combination);
        let expected = Combination {
            modifiers: keyboard::Modifiers::CONTROL | keyboard::Modifiers::ALT,
            key: Key::from_virtual_key(b'G'),
        };
        assert_eq!(keys, Some(expected));
    }

    #[test]
    fn a_feature_that_is_off_leaves_its_keys_to_the_programs() {
        let mut settings = Settings::default();
        settings.set_feature(Feature::Tiling, Switch::Off);
        let wanted = Wanted::new(&settings, NOTHING);
        assert!(!has(&wanted, Action::Tile));
        assert!(has(&wanted, Action::Calendar));
        assert_eq!(command_for(Action::Tile, &settings), None);
        assert!(command_for(Action::Calendar, &settings).is_some());
        assert_eq!(wanted.alt_tab, AltTab::Ledge);
    }

    #[test]
    fn the_arrow_keys_are_taken_only_while_windows_share_a_screen() {
        let settings = Settings::default();
        let wanted = Wanted::new(&settings, NOTHING);
        assert!(has(&wanted, Action::Tile) && !has(&wanted, Action::FocusLeft));
        let tiled = Abilities {
            tiles: Tiles::Present,
            ..NOTHING
        };
        assert!(has(&Wanted::new(&settings, tiled), Action::FocusLeft));
    }
}
