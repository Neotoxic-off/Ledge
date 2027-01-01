//! The pages of the settings, the groups on each page, and the words that explain a row.

use ledge_core::settings::{Feature, Module, QuickTile};

use super::rows::{Choice, Row};

/// A page of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Bar,
    Tools,
    Windows,
    Features,
    Shortcuts,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Bar,
        Self::Tools,
        Self::Windows,
        Self::Features,
        Self::Shortcuts,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Bar => "Bar",
            Self::Tools => "Tools",
            Self::Windows => "Windows",
            Self::Features => "Features",
            Self::Shortcuts => "Shortcuts",
        }
    }
}

/// Rows that share a card, in the order of the pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Appearance,
    Startup,
    Notifications,
    Ledge,
    Placement,
    Parts,
    Tools,
    QuickSettings,
    Switching,
    Tiling,
    Attention,
    Everyday,
    Accounts,
    Media,
    Desktop,
    Shortcuts,
}

impl Group {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Startup => "Startup",
            Self::Notifications => "Notifications",
            Self::Ledge => "Ledge",
            Self::Placement => "Placement",
            Self::Parts => "Parts, from left to right",
            Self::Tools => "Tools in the bar, from left to right",
            Self::QuickSettings => "Quick settings",
            Self::Switching => "Switching",
            Self::Tiling => "Tiling",
            Self::Attention => "Active window and mouse",
            Self::Everyday => "Every day",
            Self::Accounts => "Accounts and devices",
            Self::Media => "Sound and downloads",
            Self::Desktop => "Desktop",
            Self::Shortcuts => "Click a shortcut to change it",
        }
    }

    pub const fn section(self) -> Section {
        match self {
            Self::Appearance | Self::Startup | Self::Notifications | Self::Ledge => {
                Section::General
            }
            Self::Placement | Self::Parts => Section::Bar,
            Self::Tools | Self::QuickSettings => Section::Tools,
            Self::Switching | Self::Tiling | Self::Attention => Section::Windows,
            Self::Everyday | Self::Accounts | Self::Media | Self::Desktop => Section::Features,
            Self::Shortcuts => Section::Shortcuts,
        }
    }

    pub const fn of(row: Row) -> Self {
        match row {
            Row::Look => Self::Appearance,
            Row::Startup | Row::Choice(Choice::Session) => Self::Startup,
            Row::Quiet | Row::Banners => Self::Notifications,
            Row::Uninstall => Self::Ledge,
            Row::Choice(Choice::Edge) => Self::Placement,
            Row::Module(_) => Self::Parts,
            Row::Tool(_) => Self::Tools,
            Row::QuickTile(_) => Self::QuickSettings,
            Row::Choice(Choice::AltTab) => Self::Switching,
            Row::Choice(Choice::TilingGap | Choice::OuterGap) | Row::Rules => Self::Tiling,
            Row::Choice(Choice::InactiveOpacity | Choice::Dimming) => Self::Attention,
            Row::Choice(Choice::Clipboard) => Self::Accounts,
            Row::Feature(feature) => Self::of_feature(feature),
            Row::Shortcut(_) => Self::Shortcuts,
        }
    }

    const fn of_feature(feature: Feature) -> Self {
        match feature {
            Feature::Updates => Self::Ledge,
            Feature::AutoHide | Feature::FullScreen => Self::Placement,
            Feature::WindowAnimations => Self::Switching,
            Feature::Tiling | Feature::AutoTiling | Feature::SmartGaps | Feature::ActiveBorder => {
                Self::Tiling
            }
            Feature::WindowDrag | Feature::PointerFocus => Self::Attention,
            Feature::Search
            | Feature::Notifications
            | Feature::Notes
            | Feature::Calendar
            | Feature::YourDay
            | Feature::AiUsage
            | Feature::Calculator
            | Feature::Timer
            | Feature::Spaces => Self::Everyday,
            Feature::Mail | Feature::Phone | Feature::Call => Self::Accounts,
            Feature::Music | Feature::Lyrics | Feature::Downloads | Feature::AppVolume => {
                Self::Media
            }
            Feature::Tray | Feature::ContextMenu | Feature::Pointers => Self::Desktop,
        }
    }
}

/// One line that says what a row changes. Empty when its name says it all.
pub const fn detail_of(row: Row) -> &'static str {
    match row {
        Row::Look => "Style, colour, opacity and animations",
        Row::Startup => "Ledge opens when you sign in",
        Row::Quiet => "Notifications wait in their panel",
        Row::Banners => "Windows stays on do not disturb, without sound",
        Row::Rules => "Click an app of the bar with the right button to change them",
        Row::Uninstall => "Asks first whether to keep your notes",
        Row::Choice(choice) => detail_of_choice(choice),
        Row::Module(module) => detail_of_module(module),
        Row::Feature(feature) => detail_of_feature(feature),
        Row::QuickTile(tile) => detail_of_tile(tile),
        Row::Tool(_) | Row::Shortcut(_) => "",
    }
}

const fn detail_of_choice(choice: Choice) -> &'static str {
    match choice {
        Choice::Edge => "Where the bar is",
        Choice::AltTab => "How the open windows are shown",
        Choice::Session => "The windows of the last session, each in its place",
        Choice::Clipboard => "What you copy goes to the phone, and back",
        Choice::TilingGap => "Between two windows that share the screen",
        Choice::InactiveOpacity => "Of the windows that you do not use",
        Choice::Dimming => "Around the active window",
        Choice::OuterGap => "Between them and the sides of the screen",
    }
}

const fn detail_of_module(module: Module) -> &'static str {
    match module {
        Module::Greeting => "While no music plays",
        Module::Music | Module::Timer | Module::Downloads | Module::Call => "While there is one",
        Module::PhoneNotification | Module::LoginCode => "When one arrives",
        Module::Tray => "The small icons of the programs",
        Module::Desktops => "One dot for each virtual desktop",
        Module::Apps => "Start, pinned and open apps",
        Module::Tools => "Notes, calendar, timer and more",
        Module::SystemStatus => "Sound, quick settings and notifications",
        Module::Graphics => "How busy it is",
        Module::Disk => "The free space of the drive of Windows",
        Module::Network => "Download and upload now",
        Module::ShowDesktop => "Click again to bring the windows back",
        Module::Memory | Module::Processor | Module::Clock => "",
    }
}

const fn detail_of_tile(tile: QuickTile) -> &'static str {
    match tile {
        QuickTile::Quiet => "Do not disturb",
        QuickTile::Dark => "Dark or light, for Windows and the apps",
        QuickTile::Capture => "A picture of a part of the screen",
        QuickTile::Desktop => "Shows it, or the windows again",
        QuickTile::Cast => "To a screen without a cable",
        QuickTile::Access => "Text size, magnifier and other aids",
        QuickTile::NightLight | QuickTile::Airplane => "",
    }
}

const fn detail_of_feature(feature: Feature) -> &'static str {
    match feature {
        Feature::Search => "Every app of the PC, from its name",
        Feature::Mail => "Your unread mail, over IMAP",
        Feature::Phone => "Messages and files of an Android phone, over Wi-Fi",
        Feature::AiUsage => "What Claude Code used, read on this PC",
        Feature::Lyrics => "Looked up on lrclib.net",
        Feature::Call => "Mute, deafen or leave from the bar",
        Feature::Downloads => "Browsers, Steam and torrents",
        Feature::AppVolume => "Turn the wheel over an app that plays",
        Feature::Tray => "Also the badges and the progress of the apps",
        Feature::Spaces => "Apps that open together, each in its place",
        Feature::Tiling => "Arrange the open windows with a shortcut",
        Feature::AutoTiling => "Windows share the screen as they open and close",
        Feature::SmartGaps => "It fills the screen up to its sides",
        Feature::ActiveBorder => "In the accent colour",
        Feature::WindowDrag => "Win+drag moves from any point, the right button resizes",
        Feature::PointerFocus => "Without a click, after a short stop",
        Feature::ContextMenu => "On the desktop, files and folders",
        Feature::WindowAnimations => "Windows open from their icon and close into it",
        Feature::Pointers => "Yours come back when Ledge closes",
        Feature::AutoHide => "It comes back when you touch the edge of the screen",
        Feature::FullScreen => "For games and videos",
        Feature::Updates => "Twice a day, on GitHub",
        Feature::Notifications
        | Feature::Notes
        | Feature::Calendar
        | Feature::YourDay
        | Feature::Music
        | Feature::Calculator
        | Feature::Timer => "",
    }
}
