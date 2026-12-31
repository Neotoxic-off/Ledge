//! The list of the settings: what each row changes, in which section, and how to find it by name.

use std::borrow::Cow;

use ledge_core::{
    settings::{AltTabStyle, ClipboardSync, Edge, Feature, Module, SessionRestore, Settings},
    shortcuts::Action,
    switch::Switch,
    text::fold,
    tiling::Gap,
};

/// From nothing to [`Gap::MAX`], in steps that can be seen.
const GAPS: [i32; 8] = [0, 4, 8, 12, 16, 24, 32, Gap::MAX.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Bar,
    Windows,
    Features,
    Shortcuts,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Bar,
        Self::Windows,
        Self::Features,
        Self::Shortcuts,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Windows => "Windows",
            Self::Bar => "Bar",
            Self::Features => "Features",
            Self::Shortcuts => "Shortcuts",
        }
    }
}

/// A setting with a few values, changed one step at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Edge,
    AltTab,
    Session,
    Clipboard,
    TilingGap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Startup,
    /// Do not disturb.
    Quiet,
    /// Hold the banners of Windows.
    Banners,
    /// Opens the panel of the look.
    Look,
    Choice(Choice),
    Module(Module),
    Feature(Feature),
    Shortcut(Action),
    Uninstall,
}

impl Row {
    fn all() -> impl Iterator<Item = Self> {
        let first = [
            Self::Startup,
            Self::Quiet,
            Self::Banners,
            Self::Look,
            Self::Choice(Choice::AltTab),
            Self::Choice(Choice::Session),
            Self::Choice(Choice::Clipboard),
            Self::Choice(Choice::TilingGap),
            Self::Choice(Choice::Edge),
            Self::Uninstall,
        ];
        first
            .into_iter()
            .chain(Module::ALL.iter().copied().map(Self::Module))
            .chain(Feature::ALL.iter().copied().map(Self::Feature))
            .chain(Action::ALL.iter().copied().map(Self::Shortcut))
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Startup => "Start with Windows",
            Self::Quiet => "Do not disturb",
            Self::Banners => {
                "Only Ledge shows banners: Windows stays on do not disturb, without sound"
            }
            Self::Uninstall => "Uninstall Ledge",
            Self::Look => "Styles, colours and animations",
            Self::Choice(Choice::Edge) => "Side of the screen",
            Self::Choice(Choice::AltTab) => "Alt+Tab",
            Self::Choice(Choice::Session) => "Reopen the windows of the last session",
            Self::Choice(Choice::Clipboard) => "Share the clipboard with the phone",
            Self::Choice(Choice::TilingGap) => "Space between tiled windows",
            Self::Module(module) => module.label(),
            Self::Feature(feature) => feature.label(),
            Self::Shortcut(action) => action.label(),
        }
    }

    pub const fn section(self) -> Section {
        match self {
            Self::Choice(Choice::Edge) | Self::Module(_) => Section::Bar,
            Self::Choice(Choice::AltTab | Choice::TilingGap)
            | Self::Feature(
                Feature::Tiling
                | Feature::AutoTiling
                | Feature::ActiveBorder
                | Feature::WindowAnimations,
            ) => Section::Windows,
            Self::Startup
            | Self::Quiet
            | Self::Banners
            | Self::Look
            | Self::Choice(_)
            | Self::Uninstall => Section::General,
            Self::Feature(_) => Section::Features,
            Self::Shortcut(_) => Section::Shortcuts,
        }
    }
}

/// The rows of a section, or of every section when something is typed in the filter.
pub fn rows(section: Section, filter: &str, settings: &Settings) -> Vec<Row> {
    let filter = fold(filter.trim());
    let mut found: Vec<Row> = Row::all()
        .filter(|row| {
            if filter.is_empty() {
                row.section() == section
            } else {
                fold(row.label()).contains(&filter) || fold(row.section().label()).contains(&filter)
            }
        })
        .collect();
    // The parts of the bar are in the order of the bar; those that are off come last.
    found.sort_by_key(|row| match row {
        Row::Module(module) => {
            let shown = settings.modules.as_slice();
            let place = shown.iter().position(|other| other == module);
            (Section::Bar as u8, place.unwrap_or(shown.len()) + 1)
        }
        _ => (row.section() as u8, 0),
    });
    found
}

impl Choice {
    pub fn value(self, settings: &Settings) -> Cow<'static, str> {
        let label = match self {
            Self::Edge => settings.edge.label(),
            Self::AltTab => settings.alt_tab.label(),
            Self::Session => settings.session_restore.label(),
            Self::Clipboard => settings.clipboard_sync.label(),
            Self::TilingGap => return format!("{} px", settings.tiling_gap.0).into(),
        };
        label.into()
    }

    pub fn step(self, settings: &mut Settings, direction: Direction) {
        match self {
            Self::Edge => settings.edge = beside(Edge::ALL, settings.edge, direction),
            Self::AltTab => {
                settings.alt_tab = beside(AltTabStyle::ALL, settings.alt_tab, direction);
            }
            Self::Session => {
                let current = settings.session_restore;
                settings.session_restore = beside(SessionRestore::ALL, current, direction);
            }
            Self::Clipboard => {
                let current = settings.clipboard_sync;
                settings.clipboard_sync = beside(ClipboardSync::ALL, current, direction);
            }
            Self::TilingGap => {
                settings.tiling_gap = next_gap(settings.tiling_gap, direction);
            }
        }
    }
}

/// The tiling panel can set any gap, so the current one may lie between two steps.
fn next_gap(Gap(current): Gap, direction: Direction) -> Gap {
    let [first, .., last] = GAPS;
    let next = match direction {
        Direction::Next => GAPS.into_iter().find(|gap| *gap > current).unwrap_or(first),
        Direction::Previous => {
            let below = GAPS.into_iter().rev().find(|gap| *gap < current);
            below.unwrap_or(last)
        }
    };
    Gap(next)
}

/// The value before or after another one, in a circle.
fn beside<T: Copy + PartialEq>(all: &[T], current: T, direction: Direction) -> T {
    let place = all.iter().position(|value| *value == current).unwrap_or(0);
    let next = match direction {
        Direction::Next => place + 1,
        Direction::Previous => place + all.len() - 1,
    };
    all.iter().cycle().nth(next).copied().unwrap_or(current)
}

pub fn toggled(switch: Switch) -> Switch {
    match switch {
        Switch::On => Switch::Off,
        Switch::Off => Switch::On,
    }
}

/// Moves a part of the bar one place.
pub fn move_module(settings: &mut Settings, module: Module, direction: Direction) {
    let shown = settings.modules.as_slice();
    if let Some(place) = shown.iter().position(|other| *other == module) {
        let target = match direction {
            Direction::Previous => place.saturating_sub(1),
            Direction::Next => place + 1,
        };
        settings.modules.move_to(module, target);
    }
}

/// `Also used by Notes`, when a shortcut does several things.
pub fn conflict(settings: &Settings, action: Action) -> Option<String> {
    let shortcut = settings.shortcuts.get(action)?;
    let duplicates = settings.shortcuts.duplicates();
    let others: Vec<&str> = duplicates
        .get(&shortcut)?
        .iter()
        .filter(|other| **other != action)
        .map(|other| other.label())
        .collect();
    Some(format!("Also used by {}", others.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_found_by_name_in_every_section() {
        let settings = Settings::default();
        let found = rows(Section::General, " calc", &settings);
        assert_eq!(
            found,
            [
                Row::Feature(Feature::Calculator),
                Row::Shortcut(Action::Calculator)
            ]
        );
        assert!(rows(Section::Bar, "", &settings).contains(&Row::Choice(Choice::Edge)));
        assert_eq!(rows(Section::Bar, "zzz", &settings), []);
    }

    #[test]
    fn choices_go_round() {
        let mut settings = Settings::default();
        Choice::Edge.step(&mut settings, Direction::Next);
        assert_eq!(settings.edge, Edge::Top);
        Choice::Edge.step(&mut settings, Direction::Previous);
        assert_eq!(settings.edge, Edge::Bottom);
    }

    #[test]
    fn the_gap_goes_to_the_nearest_step_and_round() {
        let next = |gap, direction| next_gap(Gap(gap), direction).0;
        assert_eq!(next(8, Direction::Next), 12);
        assert_eq!(next(10, Direction::Next), 12);
        assert_eq!(next(10, Direction::Previous), 8);
        assert_eq!(next(48, Direction::Next), 0);
        assert_eq!(next(0, Direction::Previous), 48);
    }

    #[test]
    fn a_moved_part_changes_places() {
        let mut settings = Settings::default();
        move_module(&mut settings, Module::Clock, Direction::Previous);
        let shown = rows(Section::Bar, "", &settings);
        assert_eq!(shown.last(), Some(&Row::Module(Module::SystemStatus)));
    }

    #[test]
    fn a_shortcut_used_twice_is_reported() {
        let mut settings = Settings::default();
        assert_eq!(conflict(&settings, Action::Notes), None);
        let shortcut = settings.shortcuts.get(Action::Mail);
        settings.shortcuts.set(Action::Notes, shortcut);
        assert_eq!(
            conflict(&settings, Action::Notes).as_deref(),
            Some("Also used by Mail")
        );
    }
}
