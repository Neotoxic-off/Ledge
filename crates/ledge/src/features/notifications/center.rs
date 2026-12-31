//! What Ledge knows of the notifications, without any call to Windows.

use std::{collections::HashMap, time::Instant};

use ledge_core::spaces::SpaceNotifications;
use ledge_win::notifications::{NotificationAccess, ToastId};

use super::{Banner, Notice, code_pill::CodePill, countdown::Countdown, worker::Update};
use crate::bar::LivePill;

/// Whether the last "Clear all" can still be taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undo {
    Possible,
    Nothing,
}

#[derive(Default)]
pub struct Center {
    /// `None` until Windows answers.
    access: Option<NotificationAccess>,
    notices: Vec<Notice>,
    /// Cleared by the user, but still in Windows until the undo is over.
    cleared: Vec<ToastId>,
    unseen: usize,
    is_quiet: bool,
    /// The wish of the open space.
    space: SpaceNotifications,
    code: Option<CodePill>,
    banner: Option<(Notice, Countdown)>,
    copied: Option<ToastId>,
}

impl Center {
    pub fn apply(&mut self, update: Update, now: Instant) {
        match update {
            Update::Access(access) => self.access = Some(access),
            Update::Listed(notices) => {
                self.notices = notices;
                self.unseen = 0;
                self.banner = None;
                self.code = None;
            }
            Update::Added(notice) => self.add(notice, now),
            Update::Removed(id) => self.remove(id),
            // What Windows kept is shown again.
            Update::ClearDone => self.cleared.clear(),
            Update::Copied(id) => {
                self.copied = Some(id);
                if let Some(code) = &mut self.code {
                    code.mark_copied(id, now);
                }
            }
            // The time itself is read from the clock, and the settings keep the switch.
            Update::Tick | Update::HoldRefused => {}
        }
    }

    fn add(&mut self, notice: Notice, now: Instant) {
        // The first list and the first changes can name the same one.
        self.notices.retain(|known| known.id != notice.id);
        self.unseen += 1;
        if !self.is_quiet && self.space == SpaceNotifications::Show {
            self.banner = Some((notice.clone(), Countdown::start(now)));
        }
        if notice.code.is_some() {
            self.code = Some(CodePill::new(notice.clone(), now));
        }
        self.notices.push(notice);
    }

    fn remove(&mut self, id: ToastId) {
        self.notices.retain(|notice| notice.id != id);
        self.cleared.retain(|cleared| *cleared != id);
        self.unseen = self.unseen.min(self.notices.len());
        if self
            .banner
            .as_ref()
            .is_some_and(|(shown, _)| shown.id == id)
        {
            self.banner = None;
        }
        self.code.take_if(|code| code.notice().id == id);
    }

    pub const fn access(&self) -> Option<NotificationAccess> {
        self.access
    }

    pub const fn unseen(&self) -> usize {
        self.unseen
    }

    pub const fn mark_seen(&mut self) {
        self.unseen = 0;
    }

    pub const fn copied(&self) -> Option<ToastId> {
        self.copied
    }

    pub const fn is_quiet(&self) -> bool {
        self.is_quiet
    }

    pub fn set_quiet(&mut self, is_quiet: bool) {
        self.is_quiet = is_quiet;
        if is_quiet {
            self.banner = None;
        }
    }

    pub fn follow_space(&mut self, wish: SpaceNotifications) {
        self.space = wish;
        if wish == SpaceNotifications::Hold {
            self.banner = None;
        }
    }

    pub fn code_pill(&self, now: Instant) -> Option<(LivePill, Instant)> {
        self.code.as_ref().and_then(|code| code.pill(now))
    }

    pub fn latest_code(&self) -> Option<&Notice> {
        self.code.as_ref().map(CodePill::notice)
    }

    pub fn banner(&self, now: Instant) -> Option<Banner> {
        self.banner.as_ref().map(|(notice, countdown)| Banner {
            notice: notice.clone(),
            remaining: countdown.remaining(now),
        })
    }

    pub fn hold_banner(&mut self, is_held: bool, now: Instant) {
        if let Some((_, countdown)) = &mut self.banner {
            countdown.hold(is_held, now);
        }
    }

    pub fn close_banner(&mut self) {
        self.banner = None;
    }

    pub fn expire_banner(&mut self, now: Instant) {
        self.banner.take_if(|(_, countdown)| countdown.is_over(now));
    }

    /// Hides everything and returns what to remove from Windows once the undo is over.
    pub fn clear_all(&mut self) -> Vec<ToastId> {
        self.cleared = self.notices.iter().map(|notice| notice.id).collect();
        self.unseen = 0;
        self.banner = None;
        self.code = None;
        self.cleared.clone()
    }

    pub fn undo(&mut self) {
        self.cleared.clear();
    }

    pub const fn undo_state(&self) -> Undo {
        if self.cleared.is_empty() {
            Undo::Nothing
        } else {
            Undo::Possible
        }
    }

    /// Those that are not cleared, by app. The app with the newest one is last, so that it is next
    /// to the bar.
    pub fn notices(&self) -> Vec<Notice> {
        let mut shown: Vec<Notice> = self
            .notices
            .iter()
            .filter(|notice| !self.cleared.contains(&notice.id))
            .cloned()
            .collect();
        shown.sort_by_key(|notice| notice.time);
        let mut latest = HashMap::new();
        for (order, notice) in shown.iter().enumerate() {
            latest.insert(notice.app_name.clone(), order);
        }
        // The sort is stable: inside an app the order of time stays.
        shown.sort_by_key(|notice| latest.get(&notice.app_name).copied());
        shown
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    fn notice(id: u32, app: &str) -> Notice {
        Notice {
            id: ToastId(id),
            app_name: app.to_owned(),
            app: None,
            title: String::new(),
            body: String::new(),
            time: SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(id)),
            code: None,
        }
    }

    fn center() -> Center {
        let mut center = Center::default();
        for (id, app) in [(1, "Mail"), (2, "Chat"), (3, "Mail")] {
            center.apply(Update::Added(notice(id, app)), Instant::now());
        }
        center
    }

    fn ids(center: &Center) -> Vec<u32> {
        center.notices().iter().map(|notice| notice.id.0).collect()
    }

    #[test]
    fn notices_are_grouped_and_the_newest_app_is_last() {
        assert_eq!(ids(&center()), [2, 1, 3]);
    }

    #[test]
    fn cleared_notices_come_back_with_undo() {
        let mut center = center();
        assert_eq!(center.clear_all().len(), 3);
        assert_eq!(center.undo_state(), Undo::Possible);
        assert_eq!(ids(&center).len(), 0);
        // One that arrives meanwhile is shown.
        center.apply(Update::Added(notice(4, "Chat")), Instant::now());
        assert_eq!(ids(&center), [4]);
        center.undo();
        assert_eq!(ids(&center), [1, 3, 2, 4]);
    }

    #[test]
    fn do_not_disturb_counts_without_a_banner() {
        let mut center = center();
        center.set_quiet(true);
        center.mark_seen();
        center.apply(Update::Added(notice(4, "Chat")), Instant::now());
        assert_eq!(center.unseen(), 1);
        assert!(center.banner(Instant::now()).is_none());
    }

    #[test]
    fn a_space_holds_the_banners_without_the_switch_of_the_user() {
        let mut center = center();
        center.follow_space(SpaceNotifications::Hold);
        assert!(center.banner(Instant::now()).is_none());
        center.apply(Update::Added(notice(4, "Chat")), Instant::now());
        assert!(center.banner(Instant::now()).is_none());
        assert!(!center.is_quiet());
        center.follow_space(SpaceNotifications::Show);
        center.apply(Update::Added(notice(5, "Chat")), Instant::now());
        assert!(center.banner(Instant::now()).is_some());
    }

    #[test]
    fn banner_leaves_with_its_notice() {
        let mut center = center();
        assert!(center.banner(Instant::now()).is_some());
        center.apply(Update::Removed(ToastId(3)), Instant::now());
        assert!(center.banner(Instant::now()).is_none());
    }
}
