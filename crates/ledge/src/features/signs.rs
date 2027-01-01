//! What the features show in the bar.

use std::time::Instant;

use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::Result;

use super::{
    Features, PanelKind, Pinning, TrayItem, mail::MAIL_ICON, phone::PHONE_ICON, quick::Command,
    sound::Channel, tools::is_available, tray_pins::toggle_pin, updates::UPDATE_ICON,
};
use crate::bar::{
    LivePill, Meter, PanelSign, PillKind, Status, StatusAction, ToolSign, TrafficPill,
};

/// The panels whose sign is there while something waits for the user, unless it is in the tools.
const PANELS: [(PanelKind, char); 2] =
    [(PanelKind::Mail, MAIL_ICON), (PanelKind::Phone, PHONE_ICON)];

impl Features {
    /// Whether the bar offers Start.
    pub fn launcher(&self) -> Switch {
        self.preferences.get().feature(Feature::Search)
    }

    /// The panel behind the clock: the day, or the calendar without it.
    pub fn clock_panel(&self) -> PanelKind {
        if is_available(PanelKind::YourDay, &self.preferences.get()) {
            PanelKind::YourDay
        } else {
            PanelKind::Calendar
        }
    }

    /// What the status pill shows.
    pub fn status(&self) -> Status {
        Status {
            question: self.session.offer().map(|offer| offer.question()),
            language: self.languages.current(),
            panels: self.panel_signs(),
            sound_icon: self.sound.icon(),
            unseen: self.notifications.unseen(),
        }
    }

    pub fn turn_language(&self, steps: f32) -> Result<()> {
        self.languages.turn(steps)
    }

    pub fn use_status(&self, action: StatusAction) -> Result<()> {
        match action {
            StatusAction::ClickTray(key, button) => self.tray.click(key, button),
            StatusAction::TogglePin(key) => {
                toggle_pin(&self.preferences, &self.tray.items(), key);
                Ok(())
            }
        }
    }

    /// The icons of other programs for the bar, once the user chose them. Before, all of them: the bar
    /// folds those that take too much room.
    pub fn tray_items(&self) -> (Vec<TrayItem>, Pinning) {
        let settings = self.preferences.get();
        let items = self.tray.items();
        match settings.pinned_tray_icons.as_deref() {
            None => (items.to_vec(), Pinning::Usual),
            Some(pins) => {
                let pinned = items.iter().filter(|item| pins.contains(&item.id));
                (pinned.cloned().collect(), Pinning::Chosen)
            }
        }
    }

    /// The load of the PC, for the pills that show it.
    pub fn meter(&self, pill: PillKind) -> Option<Meter> {
        match pill {
            PillKind::Memory => Some(self.activity.meters.memory()),
            PillKind::Processor => Some(self.activity.meters.processor()),
            PillKind::Graphics => Some(self.activity.devices.graphics()),
            PillKind::Disk => Some(self.activity.devices.disk()),
            _ => None,
        }
    }

    pub fn traffic(&self) -> TrafficPill {
        self.activity.devices.traffic()
    }

    /// Uncovers the desktop, or brings the windows back.
    pub fn show_desktop(&self) {
        self.quick.run(Command::ShowDesktop);
    }

    pub fn turn_volume(&self, steps: f32) {
        self.sound.turn(Channel::Master, steps);
    }

    /// The volume, just after it changed, in the place of a pill of this width.
    pub fn new_volume(&self, width: f32) -> Option<LivePill> {
        self.shown_for_a_while(self.sound.news_pill(width))
    }

    /// What a pill shows while something runs, or `None` when it has nothing to show.
    pub fn live(&self, pill: PillKind) -> Option<LivePill> {
        match pill {
            PillKind::Music => self.music.pill(),
            PillKind::Timer => self.timers.pill(),
            PillKind::Downloads => self.downloads.pill(),
            PillKind::Call => self.phone.pill().or_else(|| self.calls.pill()),
            PillKind::PhoneMessage => self.shown_for_a_while(self.phone.news_pill()),
            PillKind::LoginCode => self.shown_for_a_while(self.notifications.code_pill()),
            _ => None,
        }
    }

    /// Asks for one more drawing when the pill must leave.
    fn shown_for_a_while(&self, pill: Option<(LivePill, Instant)>) -> Option<LivePill> {
        let (shown, until) = pill?;
        self.alarm.ring_at(until);
        Some(shown)
    }

    /// The tools of the bar whose feature is on, in the order of the user.
    pub fn tools(&self) -> Vec<ToolSign> {
        let settings = self.preferences.get();
        let panels = settings.tools.iter().copied();
        panels
            .filter(|panel| is_available(*panel, &settings))
            .map(|panel| ToolSign {
                panel,
                waiting: self.waiting(panel),
            })
            .collect()
    }

    /// The signs of what waits for the user, then the news about updates.
    fn panel_signs(&self) -> Vec<PanelSign> {
        let settings = self.preferences.get();
        let updates = self
            .updates
            .news()
            .map(|news| PanelSign::plain(PanelKind::Updates, news, UPDATE_ICON));
        PANELS
            .into_iter()
            .filter(|(panel, _)| is_available(*panel, &settings) && !settings.tools.contains(panel))
            .map(|(panel, symbol)| PanelSign {
                count: self.waiting(panel),
                ..PanelSign::plain(panel, panel.label(), symbol)
            })
            .filter(|sign| sign.count > 0)
            .chain(updates)
            .collect()
    }

    /// The number of things that wait for the user in a panel.
    fn waiting(&self, panel: PanelKind) -> usize {
        match panel {
            PanelKind::Mail => self.mail.unread(),
            PanelKind::Phone => self.phone.unseen(),
            _ => 0,
        }
    }
}
