//! The list of the settings: what each row changes, and how to find it by name.

use std::borrow::Cow;

use ledge_core::{
    bounded::Bounded,
    settings::{
        AltTabStyle, ClipboardSync, Edge, Feature, Module, QuickTile, SessionRestore, Settings,
    },
    shortcuts::Action,
    switch::Switch,
    text::fold,
    tiling::Gap,
    window_rules::Dimming,
};

use super::groups::{Group, Section, detail_of};
use crate::features::{
    PanelKind,
    tools::{TOOLS, is_available, turn_on},
};

/// From nothing to [`Gap::MAX`], in steps that can be seen.
const GAPS: [i32; 8] = [0, 4, 8, 12, 16, 24, 32, Gap::MAX.0];
const OPACITIES: [u8; 7] = [50, 60, 70, 80, 90, 95, 100];
const DIMMINGS: [u8; 7] = [0, 10, 20, 30, 40, 50, 60];

/// A setting with a few values, changed one step at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Edge,
    AltTab,
    Session,
    Clipboard,
    TilingGap,
    InactiveOpacity,
    Dimming,
    OuterGap,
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
    /// A panel in the tools of the bar.
    Tool(PanelKind),
    /// A small tile of the quick settings.
    QuickTile(QuickTile),
    Feature(Feature),
    Shortcut(Action),
    /// How many rules the windows have.
    Rules,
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
            Self::Rules,
            Self::Choice(Choice::InactiveOpacity),
            Self::Choice(Choice::Dimming),
            Self::Choice(Choice::OuterGap),
            Self::Choice(Choice::Edge),
            Self::Uninstall,
        ];
        first
            .into_iter()
            .chain(Module::ALL.iter().copied().map(Self::Module))
            .chain(TOOLS.into_iter().map(Self::Tool))
            .chain(QuickTile::ALL.iter().copied().map(Self::QuickTile))
            .chain(Feature::ALL.iter().copied().map(Self::Feature))
            .chain(Action::ALL.iter().copied().map(Self::Shortcut))
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Startup => "Start with Windows",
            Self::Quiet => "Do not disturb",
            Self::Banners => "Only Ledge shows banners",
            Self::Uninstall => "Uninstall Ledge",
            Self::Look => "Look",
            Self::Choice(Choice::Edge) => "Side of the screen",
            Self::Choice(Choice::AltTab) => "Alt+Tab",
            Self::Choice(Choice::Session) => "Reopen windows",
            Self::Choice(Choice::Clipboard) => "Shared clipboard",
            Self::Choice(Choice::TilingGap) => "Space between windows",
            Self::Choice(Choice::InactiveOpacity) => "Opacity of the other windows",
            Self::Choice(Choice::Dimming) => "Darken the screen",
            Self::Rules => "Window rules",
            Self::Choice(Choice::OuterGap) => "Space around the windows",
            Self::Module(module) => module.label(),
            Self::Tool(panel) => panel.label(),
            Self::QuickTile(tile) => tile.label(),
            Self::Feature(feature) => feature.label(),
            Self::Shortcut(action) => action.label(),
        }
    }

    /// Whether the switch of the row is on. False for a row without a switch.
    pub fn is_on(self, settings: &Settings) -> bool {
        match self {
            Self::Quiet => settings.do_not_disturb.is_on(),
            Self::Banners => settings.hold_windows_banners.is_on(),
            Self::Module(module) => settings.modules.switch(module).is_on(),
            Self::Tool(panel) => settings.tools.contains(&panel) && is_available(panel, settings),
            Self::QuickTile(tile) => settings.quick_tiles.contains(&tile),
            Self::Feature(feature) => settings.feature(feature).is_on(),
            Self::Startup
            | Self::Look
            | Self::Choice(_)
            | Self::Shortcut(_)
            | Self::Rules
            | Self::Uninstall => false,
        }
    }

    /// The parts of the bar are in the order of the bar; those that are off come last.
    fn place(self, settings: &Settings) -> usize {
        let place = match self {
            Self::Module(module) => {
                let shown = settings.modules.as_slice();
                shown.iter().position(|other| *other == module)
            }
            Self::Tool(panel) => settings.tools.iter().position(|other| *other == panel),
            Self::QuickTile(tile) => settings.quick_tiles.iter().position(|other| *other == tile),
            _ => return 0,
        };
        place.unwrap_or(usize::MAX)
    }
}

/// The rows of a section, or of every section when something is typed in the filter.
pub fn rows(section: Section, filter: &str, settings: &Settings) -> Vec<Row> {
    let filter = fold(filter.trim());
    let is_wanted = |row: &Row| {
        let group = Group::of(*row);
        if filter.is_empty() {
            return group.section() == section;
        }
        [row.label(), detail_of(*row), group.section().label()]
            .into_iter()
            .any(|words| fold(words).contains(&filter))
    };
    let mut found: Vec<Row> = Row::all().filter(is_wanted).collect();
    found.sort_by_key(|row| (Group::of(*row), row.place(settings)));
    found
}

impl Choice {
    pub fn value(self, settings: &Settings) -> Cow<'static, str> {
        let label = match self {
            Self::Edge => settings.edge.label(),
            Self::AltTab => settings.alt_tab.label(),
            Self::Session => settings.session_restore.label(),
            Self::Clipboard => settings.clipboard_sync.label(),
            Self::TilingGap => return format!("{} px", settings.tiling_gaps.inner.0).into(),
            Self::OuterGap => return format!("{} px", settings.tiling_gaps.outer.0).into(),
            Self::InactiveOpacity => {
                return format!("{} %", settings.inactive_opacity.get()).into();
            }
            Self::Dimming if settings.dimming == Dimming::MIN => "Off",
            Self::Dimming => return format!("{} %", settings.dimming.get()).into(),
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
                let gap = &mut settings.tiling_gaps.inner;
                gap.0 = next_in(&GAPS, gap.0, direction);
            }
            Self::OuterGap => {
                let gap = &mut settings.tiling_gaps.outer;
                gap.0 = next_in(&GAPS, gap.0, direction);
            }
            Self::InactiveOpacity => {
                step_percent(&mut settings.inactive_opacity, &OPACITIES, direction);
            }
            Self::Dimming => step_percent(&mut settings.dimming, &DIMMINGS, direction),
        }
    }
}

fn step_percent<const MIN: u8, const MAX: u8>(
    value: &mut Bounded<MIN, MAX>,
    steps: &[u8],
    direction: Direction,
) {
    *value = Bounded::try_from(next_in(steps, value.get(), direction)).unwrap_or(*value);
}

/// The next of `steps`, which grow, in a circle. The current value may lie between two of them: the tiling panel can
/// set any gap, and the file any value.
fn next_in<T: Copy + PartialOrd>(steps: &[T], current: T, direction: Direction) -> T {
    let next = match direction {
        Direction::Next => {
            let above = steps.iter().find(|step| **step > current);
            above.or(steps.first())
        }
        Direction::Previous => {
            let below = steps.iter().rev().find(|step| **step < current);
            below.or(steps.last())
        }
    };
    next.copied().unwrap_or(current)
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

/// Moves a part of the bar, or a tool, one place.
pub fn move_part(settings: &mut Settings, row: Row, direction: Direction) {
    let place = row.place(settings);
    let target = match direction {
        Direction::Previous => place.saturating_sub(1),
        Direction::Next => place.saturating_add(1),
    };
    match row {
        Row::Module(module) => settings.modules.move_to(module, target),
        Row::Tool(_) if place.max(target) < settings.tools.len() => {
            settings.tools.swap(place, target);
        }
        Row::QuickTile(_) if place.max(target) < settings.quick_tiles.len() => {
            settings.quick_tiles.swap(place, target);
        }
        _ => {}
    }
}

/// Puts a tool at the end of the bar, or takes it away.
pub fn toggle_tool(settings: &mut Settings, panel: PanelKind) {
    let was_on = Row::Tool(panel).is_on(settings);
    settings.tools.retain(|other| *other != panel);
    if !was_on {
        settings.tools.push(panel);
        turn_on(panel, settings);
    }
}

/// Puts a small tile at the end of the quick settings, or takes it away.
pub fn toggle_quick_tile(settings: &mut Settings, tile: QuickTile) {
    let was_on = Row::QuickTile(tile).is_on(settings);
    settings.quick_tiles.retain(|other| *other != tile);
    if !was_on {
        settings.quick_tiles.push(tile);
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
                Row::Tool(PanelKind::Calculator),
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
        let next = |gap, direction| next_in(&GAPS, gap, direction);
        assert_eq!(next(8, Direction::Next), 12);
        assert_eq!(next(10, Direction::Next), 12);
        assert_eq!(next(10, Direction::Previous), 8);
        assert_eq!(next(48, Direction::Next), 0);
        assert_eq!(next(0, Direction::Previous), 48);
    }

    #[test]
    fn a_percentage_stays_in_its_limits() {
        let mut settings = Settings::default();
        assert_eq!(Choice::Dimming.value(&settings), "Off");
        Choice::Dimming.step(&mut settings, Direction::Next);
        assert_eq!(Choice::Dimming.value(&settings), "10 %");
        for _ in 0..OPACITIES.len() {
            Choice::InactiveOpacity.step(&mut settings, Direction::Previous);
        }
        assert_eq!(Choice::InactiveOpacity.value(&settings), "100 %");
    }

    #[test]
    fn a_moved_part_changes_places() {
        let mut settings = Settings::default();
        move_part(
            &mut settings,
            Row::Module(Module::Clock),
            Direction::Previous,
        );
        let shown = rows(Section::Bar, "", &settings);
        // The parts that are off come after it.
        let last = shown.iter().rfind(|row| row.is_on(&settings));
        assert_eq!(last, Some(&Row::Module(Module::SystemStatus)));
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

    #[test]
    fn a_quick_tile_leaves_comes_back_last_and_moves() {
        let mut settings = Settings::default();
        let tile = QuickTile::Quiet;
        toggle_quick_tile(&mut settings, tile);
        assert!(!Row::QuickTile(tile).is_on(&settings));
        toggle_quick_tile(&mut settings, tile);
        assert_eq!(settings.quick_tiles.last(), Some(&tile));
        move_part(&mut settings, Row::QuickTile(tile), Direction::Next);
        assert_eq!(settings.quick_tiles.last(), Some(&tile));
        move_part(&mut settings, Row::QuickTile(tile), Direction::Previous);
        assert_eq!(settings.quick_tiles.iter().rev().nth(1), Some(&tile));
    }

    #[test]
    fn a_tool_comes_with_its_feature_and_moves() {
        let mut settings = Settings::default();
        let tool = PanelKind::AiUsage;
        assert!(!Row::Tool(tool).is_on(&settings));
        toggle_tool(&mut settings, tool);
        assert!(settings.feature(Feature::AiUsage).is_on());
        assert_eq!(settings.tools.last(), Some(&tool));
        move_part(&mut settings, Row::Tool(tool), Direction::Next);
        assert_eq!(settings.tools.last(), Some(&tool));
        move_part(&mut settings, Row::Tool(tool), Direction::Previous);
        assert_eq!(settings.tools.iter().rev().nth(1), Some(&tool));
        toggle_tool(&mut settings, tool);
        assert!(!settings.tools.contains(&tool));
    }
}
