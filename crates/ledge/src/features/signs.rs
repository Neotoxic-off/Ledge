//! What the features show in the bar.

use std::time::Instant;

use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::Result;

use super::{
    Features, PanelKind, TrayItem, input_language, mail::MAIL_ICON, phone::PHONE_ICON,
    quick::Command, sound::Channel, updates::UPDATE_ICON,
};
use crate::bar::{LivePill, Meter, PanelSign, PillKind, Status, StatusAction};

/// The features whose sign is there while something waits for the user, from left to right.
const PANELS: [(Feature, PanelKind, &str, char); 2] = [
    (Feature::Mail, PanelKind::Mail, "Mail", MAIL_ICON),
    (Feature::Phone, PanelKind::Phone, "Phone", PHONE_ICON),
];

impl Features {
    /// Whether the bar offers Start.
    pub fn launcher(&self) -> Switch {
        self.preferences.get().feature(Feature::Search)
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

    pub fn use_status(&self, action: StatusAction) -> Result<()> {
        match action {
            StatusAction::ClickTray(key, button) => self.tray.click(key, button),
            StatusAction::NextLanguage => input_language::use_next(),
            StatusAction::OpenTaskManager => {
                self.quick.run(Command::OpenTaskManager);
                Ok(())
            }
        }
    }

    pub fn tray_items(&self) -> Vec<TrayItem> {
        self.tray.items().to_vec()
    }

    /// The load of the PC, for the two pills that show it.
    pub fn meter(&self, pill: PillKind) -> Option<Meter> {
        match pill {
            PillKind::Memory => Some(self.meters.memory()),
            PillKind::Processor => Some(self.meters.processor()),
            _ => None,
        }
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

    /// The signs of what waits for the user, then the news about updates. Start opens the other panels.
    fn panel_signs(&self) -> Vec<PanelSign> {
        let settings = self.preferences.get();
        let updates = self
            .updates
            .news()
            .map(|news| PanelSign::plain(PanelKind::Updates, news, UPDATE_ICON));
        PANELS
            .into_iter()
            .filter(|(feature, ..)| settings.feature(*feature).is_on())
            .map(|(_, panel, subject, symbol)| PanelSign {
                count: self.waiting(panel),
                ..PanelSign::plain(panel, subject, symbol)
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
