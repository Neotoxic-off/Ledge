//! What the features show in the bar.

use std::time::Instant;

use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::Result;

use super::{
    Features, PanelKind, discord::CALL_ICON, downloads::DOWNLOAD_ICON, input_language,
    mail::MAIL_ICON, phone::PHONE_ICON, quick::Command, updates::UPDATE_ICON,
};
use crate::bar::{LivePill, PanelSign, PillKind, Status, StatusAction};

/// Two windows, one behind the other.
const SPACES_ICON: char = '\u{E7C4}';
/// Windows side by side.
const TILING_ICON: char = '\u{F0E2}';
/// The features with a sign, from left to right.
const PANELS: [(Feature, PanelKind, &str, char); 6] = [
    (Feature::Spaces, PanelKind::Spaces, "Spaces", SPACES_ICON),
    (Feature::Tiling, PanelKind::Tiling, "Tiling", TILING_ICON),
    (
        Feature::Downloads,
        PanelKind::Downloads,
        "Downloads",
        DOWNLOAD_ICON,
    ),
    (Feature::Mail, PanelKind::Mail, "Mail", MAIL_ICON),
    (Feature::Phone, PanelKind::Phone, "Phone", PHONE_ICON),
    (Feature::Call, PanelKind::Call, "Discord call", CALL_ICON),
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
            tray: self.tray.items().to_vec(),
            is_tray_open: false,
            language: input_language::current(),
            panels: self.panel_signs(),
            sound_icon: self.sound.icon(),
            unseen: self.notifications.unseen(),
        }
    }

    pub fn use_status(&self, action: StatusAction) -> Result<()> {
        match action {
            StatusAction::ClickTray(key, button) => self.tray.click(key, button),
            StatusAction::NextLanguage => input_language::use_next(),
            StatusAction::ShowDesktop => {
                self.quick.run(Command::ShowDesktop);
                Ok(())
            }
        }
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

    /// The signs of the features that are turned on, then the news about updates.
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
