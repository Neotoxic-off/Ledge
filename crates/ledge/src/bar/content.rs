//! What a pill shows, how wide it is and what a click on it does.

use jiff::civil::DateTime;
use ledge_win::{
    Result,
    canvas::{Align, Color, Rect},
    surface::Surface,
};

use super::{
    apps::{AppsPill, Moment},
    desktops::{DesktopAction, DesktopsPill},
    layout::{BAR_HEIGHT, SLOT_INSET},
    live::LivePill,
    meter::Meter,
    status::{Status, StatusAction},
    tools::ToolsPill,
    traffic::{self, TrafficPill},
    tray::TrayPill,
};
use crate::{
    features::PanelKind,
    hour::hour,
    ui::{Slot, TextRole, Ui},
};

const TEXT_PADDING: f32 = 16.0;
const TEXT_GAP: f32 = 8.0;
const DESKTOP_SIGN: char = '\u{E7F4}';

/// Two equal contents look the same, so nothing is redrawn.
#[derive(Clone, PartialEq)]
pub enum Content {
    Apps(AppsPill),
    Tools(ToolsPill),
    Tray(TrayPill),
    Desktops(DesktopsPill),
    Status(Status),
    /// The load of the PC: a click opens its panel.
    Meter(Meter),
    /// The speed of the network.
    Traffic(TrafficPill),
    /// A click uncovers the desktop, or brings the windows back.
    ShowDesktop,
    /// Something that runs now, such as music.
    Live(LivePill),
    /// A login code: a click copies it.
    Code(LivePill),
    Clock {
        /// What a click opens.
        panel: PanelKind,
        time: String,
        date: String,
    },
}

/// What a click on part of a pill asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PillAction {
    /// The position of the application in the pill.
    ActivateApp(usize),
    NewInstance(usize),
    OpenMenu(usize),
    /// The menu of the pill itself.
    OpenPillMenu,
    /// The wheel turned; positive steps go up.
    TurnVolume(f32),
    TurnLanguage(f32),
    /// The wheel turned over an application with Ctrl.
    ChangeVolume(usize, f32),
    CopyCode,
    ShowDesktop,
    /// Opens the panel, or closes it.
    TogglePanel(PanelKind),
    /// Shows all the tray icons, or only the first ones.
    ToggleTray,
    Desktops(DesktopAction),
    Status(StatusAction),
}

impl Content {
    pub fn clock(now: DateTime, panel: PanelKind) -> Self {
        Self::Clock {
            panel,
            time: hour(now.time()),
            date: now.strftime("%a %-d").to_string(),
        }
    }

    pub fn width(&self, surface: &Surface) -> Result<f32> {
        match self {
            Self::Apps(apps) => Ok(apps.width()),
            Self::Tools(tools) => Ok(tools.width()),
            Self::Tray(tray) => Ok(tray.width()),
            Self::Desktops(desktops) => Ok(desktops.width()),
            Self::Status(status) => status.width(surface),
            Self::Live(live) | Self::Code(live) => Ok(live.width),
            Self::Meter(meter) => Ok(meter.width()),
            Self::Traffic(_) => Ok(traffic::WIDTH),
            // A circle.
            Self::ShowDesktop => Ok(BAR_HEIGHT),
            Self::Clock { time, date, .. } => {
                let measure = |text: &str, role: TextRole| {
                    surface.measure(text, &role.style(Color::WHITE, Align::Left), f32::MAX)
                };
                let time = measure(time, TextRole::Strong)?.width;
                let date = measure(date, TextRole::Label)?.width;
                Ok(2.0 * TEXT_PADDING + time + TEXT_GAP + date)
            }
        }
    }

    pub fn draw(
        &self,
        ui: &mut Ui<'_, '_, PillAction>,
        width: f32,
        moment: Moment<'_>,
    ) -> Result<()> {
        match self {
            Self::Apps(apps) => apps.draw(ui, moment),
            Self::Tools(tools) => tools.draw(ui),
            Self::Tray(tray) => tray.draw(ui),
            Self::Desktops(desktops) => desktops.draw(ui, moment),
            Self::Status(status) => status.draw(ui, width),
            Self::Meter(meter) => meter.draw(ui),
            Self::Traffic(traffic) => traffic.draw(ui),
            Self::ShowDesktop => {
                let area = Rect::new(0.0, 0.0, width, BAR_HEIGHT);
                ui.region(Slot {
                    area: area.inset(SLOT_INSET),
                    name: "Show desktop",
                    action: PillAction::ShowDesktop,
                });
                ui.icon(DESKTOP_SIGN, area)
            }
            Self::Live(live) => live.draw(ui, &live.name(), PillAction::TogglePanel(live.panel)),
            // Without its title, which holds the code: other programs can read a name.
            Self::Code(code) => code.draw(ui, code.subject, PillAction::CopyCode),
            Self::Clock { panel, time, date } => {
                ui.region(Slot {
                    area: Rect::new(0.0, 0.0, width, BAR_HEIGHT).inset(SLOT_INSET),
                    name: panel.label(),
                    action: PillAction::TogglePanel(*panel),
                });
                let (canvas, theme) = (ui.canvas, ui.theme);
                let line = Rect::new(TEXT_PADDING, 0.0, width - 2.0 * TEXT_PADDING, BAR_HEIGHT);
                let date_style = TextRole::Label.style(theme.muted, Align::Left);
                canvas.text(date, line, &date_style)?;
                let time_style = TextRole::Strong.style(theme.text, Align::Right);
                canvas.text(time, line, &time_style)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_shows_hours_minutes_and_day() {
        let now = jiff::civil::date(2026, 12, 31).at(9, 5, 0, 0);
        let Content::Clock { time, date, .. } = Content::clock(now, PanelKind::YourDay) else {
            unreachable!("clock always builds a clock");
        };
        assert_eq!((time.as_str(), date.as_str()), ("09:05", "Thu 31"));
    }
}
