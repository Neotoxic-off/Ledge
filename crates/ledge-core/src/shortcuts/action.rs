//! What a shortcut can do, and the default shortcuts.

use super::key::{Key, Modifiers};
use super::shortcut::Shortcut;
use crate::spaces::SpaceNumber;

choices! {
    /// Something a shortcut can do.
    Action {
        Start => "Start and search",
        QuickSettings => "Quick settings",
        Sound => "Sound",
        Power => "Power",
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

const DEFAULTS: [(Action, Modifiers, Key); 66] = [
    (Action::Start, WIN_ALT, Key::ascii(b'S')),
    (Action::QuickSettings, WIN_ALT, Key::ascii(b'A')),
    (Action::Sound, WIN_ALT, Key::ascii(b'V')),
    (Action::Power, WIN_ALT, Key::ascii(b'X')),
    (Action::YourDay, WIN_ALT, Key::ascii(b'Y')),
    (Action::AiUsage, WIN_ALT, Key::ascii(b'I')),
    (Action::Notifications, WIN_ALT, Key::ascii(b'N')),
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
}
