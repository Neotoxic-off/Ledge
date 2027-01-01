//! What each action of the settings does, and the switch that takes it away.

use ledge_core::{
    settings::Feature,
    shortcuts::{Action, DesktopUse},
};

use super::Command;
use crate::features::{
    ActiveCommand, DesktopCommand, Filling, PanelKind, TileCommand, TileStep, WindowCommand,
};

pub(super) fn command_of(action: Action) -> Option<Command> {
    if let Some(number) = action.space_number() {
        return Some(Command::Space(number));
    }
    match action {
        Action::Bar => return Some(Command::Bar),
        Action::RestoreSession => return Some(Command::RestoreSession),
        _ => {}
    }
    tile_command_of(action)
        .map(Command::Tile)
        .or_else(|| panel_of(action).map(Command::Panel))
        .or_else(|| desktop_command_of(action).map(Command::Desktop))
        .or_else(|| window_command_of(action).map(Command::Window))
}

fn desktop_command_of(action: Action) -> Option<DesktopCommand> {
    match action {
        Action::LastDesktop => Some(DesktopCommand::Last),
        Action::NextDesktop => Some(DesktopCommand::Step(1)),
        Action::PreviousDesktop => Some(DesktopCommand::Step(-1)),
        _ => match action.desktop()? {
            (number, DesktopUse::Go) => Some(DesktopCommand::GoTo(number)),
            _ => None,
        },
    }
}

fn window_command_of(action: Action) -> Option<WindowCommand> {
    use ledge_core::tiling::Direction::{Down, Left, Right, Up};
    let command = match action {
        Action::Scratchpad => return Some(WindowCommand::Scratchpad),
        Action::ToScratchpad => ActiveCommand::PutAway,
        Action::Pin => ActiveCommand::Pin,
        Action::FillScreen => ActiveCommand::Fill(Filling::Screen),
        Action::FillArea => ActiveCommand::Fill(Filling::Area),
        Action::Centre => ActiveCommand::Centre,
        Action::MoveLeft => ActiveCommand::Move(Left),
        Action::MoveRight => ActiveCommand::Move(Right),
        Action::MoveUp => ActiveCommand::Move(Up),
        Action::MoveDown => ActiveCommand::Move(Down),
        _ => match action.desktop()? {
            (number, DesktopUse::Send) => ActiveCommand::Send(number),
            (number, DesktopUse::Take) => ActiveCommand::Take(number),
            (_, DesktopUse::Go) => return None,
        },
    };
    Some(WindowCommand::Active(command))
}

fn tile_command_of(action: Action) -> Option<TileCommand> {
    use ledge_core::tiling::Step::{Next, Previous};
    let step = match action {
        Action::Tile => return Some(TileCommand::Share),
        Action::Float => return Some(TileCommand::Float),
        Action::NextLayout => TileStep::NextLayout,
        Action::FocusNext => TileStep::FocusBeside(Next),
        Action::FocusPrevious => TileStep::FocusBeside(Previous),
        Action::FocusLast => TileStep::FocusLast,
        Action::TurnSplit => TileStep::TurnSplit,
        Action::SwapSplit => TileStep::SwapSplit,
        Action::NextTab => TileStep::ShowTab(Next),
        Action::PreviousTab => TileStep::ShowTab(Previous),
        Action::LeaveGroup => TileStep::LeaveGroup,
        Action::Dissolve => TileStep::Dissolve,
        Action::Promote => TileStep::Promote,
        Action::MoreMain => TileStep::Mains(Next),
        Action::FewerMain => TileStep::Mains(Previous),
        Action::OwnSize => TileStep::OwnSize,
        Action::NextScreen => TileStep::NextScreen,
        _ => directed_step_of(action)?,
    };
    Some(TileCommand::Step(step))
}

const fn directed_step_of(action: Action) -> Option<TileStep> {
    use ledge_core::tiling::Direction::{Down, Left, Right, Up};
    Some(match action {
        Action::FocusLeft => TileStep::Focus(Left),
        Action::FocusRight => TileStep::Focus(Right),
        Action::FocusUp => TileStep::Focus(Up),
        Action::FocusDown => TileStep::Focus(Down),
        Action::SwapLeft => TileStep::Swap(Left),
        Action::SwapRight => TileStep::Swap(Right),
        Action::SwapUp => TileStep::Swap(Up),
        Action::SwapDown => TileStep::Swap(Down),
        Action::ResizeLeft => TileStep::Resize(Left),
        Action::ResizeRight => TileStep::Resize(Right),
        Action::ResizeUp => TileStep::Resize(Up),
        Action::ResizeDown => TileStep::Resize(Down),
        Action::OpenLeft => TileStep::ChooseSide(Left),
        Action::OpenRight => TileStep::ChooseSide(Right),
        Action::OpenUp => TileStep::ChooseSide(Up),
        Action::OpenDown => TileStep::ChooseSide(Down),
        Action::GroupLeft => TileStep::Group(Left),
        Action::GroupRight => TileStep::Group(Right),
        Action::GroupUp => TileStep::Group(Up),
        Action::GroupDown => TileStep::Group(Down),
        _ => return None,
    })
}

const fn panel_of(action: Action) -> Option<PanelKind> {
    Some(match action {
        Action::Start => PanelKind::Start,
        // The panel has every icon, those that the bar does not show too.
        Action::QuickSettings | Action::TrayIcons => PanelKind::QuickSettings,
        Action::Sound => PanelKind::Sound,
        Action::Power => PanelKind::Power,
        Action::WindowsTools => PanelKind::PillMenu,
        Action::YourDay => PanelKind::YourDay,
        Action::AiUsage => PanelKind::AiUsage,
        Action::Notifications => PanelKind::Notifications,
        Action::Mail => PanelKind::Mail,
        Action::Phone => PanelKind::Phone,
        Action::Notes => PanelKind::Notes,
        Action::Calendar => PanelKind::Calendar,
        Action::Calculator => PanelKind::Calculator,
        Action::Timer => PanelKind::Timer,
        Action::Downloads => PanelKind::Downloads,
        Action::Music => PanelKind::Music,
        Action::Call => PanelKind::Call,
        Action::Look => PanelKind::Look,
        Action::Settings => PanelKind::Settings,
        _ => return None,
    })
}

/// The switch that takes an action away, when it has one.
pub(super) fn feature_of(action: Action) -> Option<Feature> {
    if action.space_number().is_some() {
        return Some(Feature::Spaces);
    }
    if tile_command_of(action).is_some() {
        return Some(Feature::Tiling);
    }
    Some(match action {
        Action::Start => Feature::Search,
        Action::Notifications => Feature::Notifications,
        Action::Mail => Feature::Mail,
        Action::Phone => Feature::Phone,
        Action::Notes => Feature::Notes,
        Action::Calendar => Feature::Calendar,
        Action::YourDay => Feature::YourDay,
        Action::AiUsage => Feature::AiUsage,
        Action::Music => Feature::Music,
        Action::Call => Feature::Call,
        Action::Downloads => Feature::Downloads,
        Action::Calculator => Feature::Calculator,
        Action::Timer => Feature::Timer,
        _ => return None,
    })
}
