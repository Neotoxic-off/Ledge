//! What a shortcut can do, and the default shortcuts.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};

use super::key::{Key, Modifiers};
use super::shortcut::Shortcut;
use crate::spaces::SpaceNumber;
use crate::window_rules::DesktopNumber;

choices! {
    /// Something a shortcut can do.
    Action {
        Start => "Start and search",
        QuickSettings => "Quick settings",
        Sound => "Sound",
        Power => "Power",
        WindowsTools => "Tools of Windows",
        TrayIcons => "Icons of the programs in the background",
        YourDay => "Your day",
        AiUsage => "AI usage",
        Notifications => "Notifications",
        Mail => "Mail",
        Phone => "Phone",
        Notes => "Notes",
        Calendar => "Calendar",
        Calculator => "Calculator",
        Timer => "Timer",
        Downloads => "Downloads",
        Music => "Music",
        Call => "Call",
        Look => "Look",
        Settings => "Settings",
        Bar => "Keyboard in the bar",
        RestoreSession => "Restore the session",
        Space1 => "Space 1",
        Space2 => "Space 2",
        Space3 => "Space 3",
        Space4 => "Space 4",
        Space5 => "Space 5",
        Space6 => "Space 6",
        Space7 => "Space 7",
        Space8 => "Space 8",
        Space9 => "Space 9",
        Tile => "Tile the windows",
        Float => "Let the window float, or tile it again",
        NextLayout => "Next tiling layout",
        FocusLeft => "Focus the window on the left",
        FocusRight => "Focus the window on the right",
        FocusUp => "Focus the window above",
        FocusDown => "Focus the window below",
        SwapLeft => "Swap with the window on the left",
        SwapRight => "Swap with the window on the right",
        SwapUp => "Swap with the window above",
        SwapDown => "Swap with the window below",
        Desktop1 => "Desktop 1",
        Desktop2 => "Desktop 2",
        Desktop3 => "Desktop 3",
        Desktop4 => "Desktop 4",
        Desktop5 => "Desktop 5",
        Desktop6 => "Desktop 6",
        Desktop7 => "Desktop 7",
        Desktop8 => "Desktop 8",
        Desktop9 => "Desktop 9",
        LastDesktop => "Last desktop used",
        NextDesktop => "Desktop on the right",
        PreviousDesktop => "Desktop on the left",
        SendToDesktop1 => "Send the window to desktop 1",
        SendToDesktop2 => "Send the window to desktop 2",
        SendToDesktop3 => "Send the window to desktop 3",
        SendToDesktop4 => "Send the window to desktop 4",
        SendToDesktop5 => "Send the window to desktop 5",
        SendToDesktop6 => "Send the window to desktop 6",
        SendToDesktop7 => "Send the window to desktop 7",
        SendToDesktop8 => "Send the window to desktop 8",
        SendToDesktop9 => "Send the window to desktop 9",
        TakeToDesktop1 => "Take the window to desktop 1",
        TakeToDesktop2 => "Take the window to desktop 2",
        TakeToDesktop3 => "Take the window to desktop 3",
        TakeToDesktop4 => "Take the window to desktop 4",
        TakeToDesktop5 => "Take the window to desktop 5",
        TakeToDesktop6 => "Take the window to desktop 6",
        TakeToDesktop7 => "Take the window to desktop 7",
        TakeToDesktop8 => "Take the window to desktop 8",
        TakeToDesktop9 => "Take the window to desktop 9",
        Scratchpad => "Show or hide the scratchpad",
        ToScratchpad => "Put the window in the scratchpad, or take it out",
        Pin => "Keep the window in front",
        FillScreen => "Window over the whole screen",
        FillArea => "Window as large as the gaps allow",
        Centre => "Centre the window",
        MoveLeft => "Move the window to the left",
        MoveRight => "Move the window to the right",
        MoveUp => "Move the window up",
        MoveDown => "Move the window down",
        FocusNext => "Focus the next window",
        FocusPrevious => "Focus the previous window",
        FocusLast => "Focus the last active window",
        ResizeLeft => "Move the border to the left",
        ResizeRight => "Move the border to the right",
        ResizeUp => "Move the border up",
        ResizeDown => "Move the border down",
        TurnSplit => "Turn the split",
        SwapSplit => "Swap the sides of the split",
        OpenLeft => "Open the next window on the left",
        OpenRight => "Open the next window on the right",
        OpenUp => "Open the next window above",
        OpenDown => "Open the next window below",
        GroupLeft => "Group with the window on the left",
        GroupRight => "Group with the window on the right",
        GroupUp => "Group with the window above",
        GroupDown => "Group with the window below",
        NextTab => "Next window of the group",
        PreviousTab => "Previous window of the group",
        LeaveGroup => "Take the window out of its group",
        Dissolve => "Dissolve the group",
        Promote => "Swap with the main window",
        MoreMain => "One more window in the main area",
        FewerMain => "One window less in the main area",
        OwnSize => "Let the window keep its own size",
        NextScreen => "Move the window to the next screen",
    }
}

const WIN_ALT: Modifiers = Modifiers::WIN.with(Modifiers::ALT);
const CTRL_ALT: Modifiers = Modifiers::CTRL.with(Modifiers::ALT);
const CTRL_ALT_SHIFT: Modifiers = CTRL_ALT.with(Modifiers::SHIFT);

/// Windows uses these with the digits for the buttons of its taskbar, which is hidden. `Ctrl+Alt` would not do: it is
/// the `AltGr` key, which types `#`, `{` or `@` with the digits of many keyboards.
const WIN_CTRL: Modifiers = Modifiers::WIN.with(Modifiers::CTRL);
const WIN_SHIFT: Modifiers = Modifiers::WIN.with(Modifiers::SHIFT);
const WIN_CTRL_SHIFT: Modifiers = WIN_CTRL.with(Modifiers::SHIFT);

const DEFAULTS: [(Action, Modifiers, Key); 106] = [
    (Action::Start, WIN_ALT, Key::ascii(b'S')),
    (Action::QuickSettings, Modifiers::WIN, Key::ascii(b'A')),
    (Action::Sound, WIN_CTRL, Key::ascii(b'V')),
    (Action::Power, WIN_ALT, Key::ascii(b'X')),
    (Action::WindowsTools, Modifiers::WIN, Key::ascii(b'X')),
    (Action::TrayIcons, Modifiers::WIN, Key::ascii(b'B')),
    (Action::YourDay, WIN_ALT, Key::ascii(b'Y')),
    (Action::AiUsage, WIN_ALT, Key::ascii(b'I')),
    (Action::Notifications, Modifiers::WIN, Key::ascii(b'N')),
    (Action::Mail, WIN_ALT, Key::ascii(b'M')),
    (Action::Phone, WIN_ALT, Key::ascii(b'P')),
    (Action::Notes, WIN_ALT, Key::ascii(b'E')),
    (Action::Calendar, WIN_ALT, Key::ascii(b'C')),
    (Action::Calculator, WIN_ALT, Key::ascii(b'Q')),
    (Action::Timer, WIN_ALT, Key::ascii(b'T')),
    (Action::Downloads, WIN_ALT, Key::ascii(b'L')),
    (Action::Music, WIN_ALT, Key::ascii(b'U')),
    (Action::Call, WIN_ALT, Key::ascii(b'D')),
    (Action::Look, WIN_ALT, Key::ascii(b'K')),
    (Action::Settings, WIN_ALT, Key::ascii(b'O')),
    (Action::Bar, WIN_ALT, Key::ascii(b'F')),
    (Action::RestoreSession, WIN_ALT, Key::ascii(b'0')),
    (Action::Space1, WIN_ALT, Key::ascii(b'1')),
    (Action::Space2, WIN_ALT, Key::ascii(b'2')),
    (Action::Space3, WIN_ALT, Key::ascii(b'3')),
    (Action::Space4, WIN_ALT, Key::ascii(b'4')),
    (Action::Space5, WIN_ALT, Key::ascii(b'5')),
    (Action::Space6, WIN_ALT, Key::ascii(b'6')),
    (Action::Space7, WIN_ALT, Key::ascii(b'7')),
    (Action::Space8, WIN_ALT, Key::ascii(b'8')),
    (Action::Space9, WIN_ALT, Key::ascii(b'9')),
    (Action::Tile, CTRL_ALT, Key::ascii(b'G')),
    (Action::Float, CTRL_ALT, Key::ascii(b'F')),
    (Action::NextLayout, CTRL_ALT, Key::ascii(b'L')),
    (Action::FocusLeft, CTRL_ALT, Key::LEFT),
    (Action::FocusRight, CTRL_ALT, Key::RIGHT),
    (Action::FocusUp, CTRL_ALT, Key::UP),
    (Action::FocusDown, CTRL_ALT, Key::DOWN),
    (Action::SwapLeft, CTRL_ALT_SHIFT, Key::LEFT),
    (Action::SwapRight, CTRL_ALT_SHIFT, Key::RIGHT),
    (Action::SwapUp, CTRL_ALT_SHIFT, Key::UP),
    (Action::SwapDown, CTRL_ALT_SHIFT, Key::DOWN),
    (Action::Desktop1, WIN_CTRL, Key::ascii(b'1')),
    (Action::Desktop2, WIN_CTRL, Key::ascii(b'2')),
    (Action::Desktop3, WIN_CTRL, Key::ascii(b'3')),
    (Action::Desktop4, WIN_CTRL, Key::ascii(b'4')),
    (Action::Desktop5, WIN_CTRL, Key::ascii(b'5')),
    (Action::Desktop6, WIN_CTRL, Key::ascii(b'6')),
    (Action::Desktop7, WIN_CTRL, Key::ascii(b'7')),
    (Action::Desktop8, WIN_CTRL, Key::ascii(b'8')),
    (Action::Desktop9, WIN_CTRL, Key::ascii(b'9')),
    (Action::SendToDesktop1, WIN_SHIFT, Key::ascii(b'1')),
    (Action::SendToDesktop2, WIN_SHIFT, Key::ascii(b'2')),
    (Action::SendToDesktop3, WIN_SHIFT, Key::ascii(b'3')),
    (Action::SendToDesktop4, WIN_SHIFT, Key::ascii(b'4')),
    (Action::SendToDesktop5, WIN_SHIFT, Key::ascii(b'5')),
    (Action::SendToDesktop6, WIN_SHIFT, Key::ascii(b'6')),
    (Action::SendToDesktop7, WIN_SHIFT, Key::ascii(b'7')),
    (Action::SendToDesktop8, WIN_SHIFT, Key::ascii(b'8')),
    (Action::SendToDesktop9, WIN_SHIFT, Key::ascii(b'9')),
    (Action::TakeToDesktop1, WIN_CTRL_SHIFT, Key::ascii(b'1')),
    (Action::TakeToDesktop2, WIN_CTRL_SHIFT, Key::ascii(b'2')),
    (Action::TakeToDesktop3, WIN_CTRL_SHIFT, Key::ascii(b'3')),
    (Action::TakeToDesktop4, WIN_CTRL_SHIFT, Key::ascii(b'4')),
    (Action::TakeToDesktop5, WIN_CTRL_SHIFT, Key::ascii(b'5')),
    (Action::TakeToDesktop6, WIN_CTRL_SHIFT, Key::ascii(b'6')),
    (Action::TakeToDesktop7, WIN_CTRL_SHIFT, Key::ascii(b'7')),
    (Action::TakeToDesktop8, WIN_CTRL_SHIFT, Key::ascii(b'8')),
    (Action::TakeToDesktop9, WIN_CTRL_SHIFT, Key::ascii(b'9')),
    (Action::LastDesktop, WIN_CTRL, Key::ascii(b'0')),
    (Action::Scratchpad, CTRL_ALT, Key::ascii(b'S')),
    (Action::ToScratchpad, CTRL_ALT_SHIFT, Key::ascii(b'S')),
    (Action::Pin, CTRL_ALT, Key::ascii(b'P')),
    (Action::FillScreen, CTRL_ALT, Key::ENTER),
    (Action::FillArea, CTRL_ALT_SHIFT, Key::ENTER),
    (Action::Centre, CTRL_ALT, Key::ascii(b'C')),
    (Action::MoveLeft, WIN_CTRL_SHIFT, Key::LEFT),
    (Action::MoveRight, WIN_CTRL_SHIFT, Key::RIGHT),
    (Action::MoveUp, WIN_CTRL_SHIFT, Key::UP),
    (Action::MoveDown, WIN_CTRL_SHIFT, Key::DOWN),
    (Action::FocusNext, CTRL_ALT, Key::ascii(b'N')),
    (Action::FocusPrevious, CTRL_ALT_SHIFT, Key::ascii(b'N')),
    (Action::FocusLast, CTRL_ALT, Key::ascii(b'B')),
    (Action::ResizeLeft, CTRL_ALT_SHIFT, Key::ascii(b'H')),
    (Action::ResizeRight, CTRL_ALT_SHIFT, Key::ascii(b'L')),
    (Action::ResizeUp, CTRL_ALT_SHIFT, Key::ascii(b'K')),
    (Action::ResizeDown, CTRL_ALT_SHIFT, Key::ascii(b'J')),
    (Action::TurnSplit, CTRL_ALT, Key::ascii(b'J')),
    (Action::SwapSplit, CTRL_ALT, Key::ascii(b'X')),
    (Action::OpenLeft, CTRL_ALT, Key::HOME),
    (Action::OpenRight, CTRL_ALT, Key::END),
    (Action::OpenUp, CTRL_ALT, Key::PAGE_UP),
    (Action::OpenDown, CTRL_ALT, Key::PAGE_DOWN),
    (Action::GroupLeft, CTRL_ALT_SHIFT, Key::HOME),
    (Action::GroupRight, CTRL_ALT_SHIFT, Key::END),
    (Action::GroupUp, CTRL_ALT_SHIFT, Key::PAGE_UP),
    (Action::GroupDown, CTRL_ALT_SHIFT, Key::PAGE_DOWN),
    (Action::NextTab, CTRL_ALT, Key::ascii(b'T')),
    (Action::PreviousTab, CTRL_ALT_SHIFT, Key::ascii(b'T')),
    (Action::LeaveGroup, CTRL_ALT, Key::ascii(b'O')),
    (Action::Dissolve, CTRL_ALT_SHIFT, Key::ascii(b'O')),
    (Action::Promote, CTRL_ALT, Key::ascii(b'M')),
    (Action::MoreMain, CTRL_ALT, Key::ascii(b'I')),
    (Action::FewerMain, CTRL_ALT_SHIFT, Key::ascii(b'I')),
    (Action::OwnSize, CTRL_ALT, Key::ascii(b'K')),
    (Action::NextScreen, CTRL_ALT, Key::ascii(b'W')),
];

/// What a key does with the desktop of its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopUse {
    /// The user goes there.
    Go,
    /// The active window goes there alone.
    Send,
    /// The user goes there with the active window.
    Take,
}

const GO: [Action; 9] = [
    Action::Desktop1,
    Action::Desktop2,
    Action::Desktop3,
    Action::Desktop4,
    Action::Desktop5,
    Action::Desktop6,
    Action::Desktop7,
    Action::Desktop8,
    Action::Desktop9,
];
const SEND: [Action; 9] = [
    Action::SendToDesktop1,
    Action::SendToDesktop2,
    Action::SendToDesktop3,
    Action::SendToDesktop4,
    Action::SendToDesktop5,
    Action::SendToDesktop6,
    Action::SendToDesktop7,
    Action::SendToDesktop8,
    Action::SendToDesktop9,
];
const TAKE: [Action; 9] = [
    Action::TakeToDesktop1,
    Action::TakeToDesktop2,
    Action::TakeToDesktop3,
    Action::TakeToDesktop4,
    Action::TakeToDesktop5,
    Action::TakeToDesktop6,
    Action::TakeToDesktop7,
    Action::TakeToDesktop8,
    Action::TakeToDesktop9,
];

impl Action {
    #[must_use]
    pub fn default_shortcut(self) -> Option<Shortcut> {
        DEFAULTS
            .iter()
            .find(|(action, ..)| *action == self)
            .map(|(_, modifiers, key)| Shortcut {
                modifiers: *modifiers,
                key: *key,
            })
    }

    /// The space to open, for the actions that open one.
    #[must_use]
    pub fn space_number(self) -> Option<SpaceNumber> {
        let number = match self {
            Self::Space1 => 1,
            Self::Space2 => 2,
            Self::Space3 => 3,
            Self::Space4 => 4,
            Self::Space5 => 5,
            Self::Space6 => 6,
            Self::Space7 => 7,
            Self::Space8 => 8,
            Self::Space9 => 9,
            _ => return None,
        };
        SpaceNumber::try_from(number).ok()
    }

    /// The desktop of the actions that have one.
    #[must_use]
    pub fn desktop(self) -> Option<(DesktopNumber, DesktopUse)> {
        let uses = [
            (GO, DesktopUse::Go),
            (SEND, DesktopUse::Send),
            (TAKE, DesktopUse::Take),
        ];
        uses.into_iter().find_map(|(actions, wanted)| {
            let number = (1..).zip(actions).find(|(_, action)| *action == self)?.0;
            Some((DesktopNumber::try_from(number).ok()?, wanted))
        })
    }

    /// The name that [`Action::from_name`] reads.
    #[must_use]
    pub fn name(self) -> String {
        let name = serde_json::to_value(self).ok();
        let name = name.as_ref().and_then(serde_json::Value::as_str);
        name.unwrap_or_default().to_owned()
    }

    /// The name of the action in the settings file and on the command line, such as `focus-left`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let text: StrDeserializer<'_, ValueError> = name.into_deserializer();
        Self::deserialize(text).ok()
    }
}
