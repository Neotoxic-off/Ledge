//! The notifications of Windows: a list by app, and a banner for a new one.

mod center;
mod code_pill;
mod countdown;
mod notice;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    time::Instant,
};

use ledge_core::{spaces::SpaceNotifications, switch::Switch};
use ledge_win::{
    banners,
    notifications::{NotificationAccess, ToastId},
    shell::Waker,
};

use crate::{bar::LivePill, preferences::Preferences, worker::Worker};
use center::Center;
pub use center::Undo;
pub use notice::Notice;
pub use view::NotificationsView;
use worker::{Request, Update, Wanted};

/// What the bar shows about the notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unseen {
    pub count: usize,
    pub is_quiet: bool,
}

/// The banner of a new notification.
#[derive(Clone, PartialEq)]
pub struct Banner {
    pub notice: Notice,
    /// The part of its time that is left, from 1 to 0.
    pub remaining: f32,
}

pub struct Notifications {
    preferences: Rc<Preferences>,
    center: RefCell<Center>,
    worker: Worker<Request, Update>,
    /// The switch of the settings, as last applied.
    switch: Cell<Switch>,
    /// Whether the banners of Windows are held, as last applied. `None` until Ledge has started.
    hold: Cell<Option<Switch>>,
    is_ticking: Cell<bool>,
}

impl Notifications {
    /// What to give back to Windows is kept in `folder`.
    pub fn start(waker: Waker, folder: &Path, preferences: Rc<Preferences>) -> Self {
        let journal = folder.join(banners::JOURNAL_FILE);
        let mut center = Center::default();
        center.set_quiet(preferences.get().do_not_disturb.is_on());
        Self {
            preferences,
            center: RefCell::new(center),
            // Ledge waits for it: a change to Windows must not come after what gives it back.
            worker: Worker::start("notifications", waker, move |requests, reporter| {
                worker::run(requests, reporter, &journal);
            })
            .writing(),
            hold: Cell::new(None),
            switch: Cell::new(Switch::Off),
            is_ticking: Cell::new(false),
        }
    }

    /// Applies the switches of the settings.
    pub fn follow(&self, switch: Switch) {
        let hold = self.preferences.get().hold_windows_banners;
        let before = self.hold.replace(Some(hold));
        let has_switched = self.switch.replace(switch) != switch;
        if has_switched || before.unwrap_or(Switch::Off) != hold {
            self.request(Request::Follow(self.wanted()));
        }
        if before == Some(Switch::Off) && hold.is_on() {
            self.request(Request::CheckHold);
        }
        self.follow_quiet();
    }

    /// Do not disturb changes here, in the quick settings and in the settings.
    fn follow_quiet(&self) {
        let quiet = self.preferences.get().do_not_disturb;
        self.center.borrow_mut().set_quiet(quiet.is_on());
        self.follow_banner();
    }

    pub fn poll(&self) {
        let now = Instant::now();
        let mut center = self.center.borrow_mut();
        let mut is_refused = false;
        for update in self.worker.updates() {
            is_refused |= matches!(update, Update::HoldRefused);
            center.apply(update, now);
        }
        center.expire_banner(now);
        drop(center);
        if is_refused {
            self.hold.set(Some(Switch::Off));
            self.preferences
                .change(|settings| settings.hold_windows_banners = Switch::Off);
        }
        self.follow_banner();
    }

    /// `None` when the notifications are turned off in the settings.
    pub fn unseen(&self) -> Option<Unseen> {
        let center = self.center.borrow();
        self.switch.get().is_on().then(|| Unseen {
            count: center.unseen(),
            is_quiet: center.is_quiet(),
        })
    }

    pub fn banner(&self) -> Option<Banner> {
        self.center.borrow().banner(Instant::now())
    }

    /// Stops the time of the banner while the pointer is on it.
    pub fn hold_banner(&self, is_held: bool) {
        self.center
            .borrow_mut()
            .hold_banner(is_held, Instant::now());
    }

    pub fn close_banner(&self) {
        self.center.borrow_mut().close_banner();
        self.follow_banner();
    }

    /// Keeps the banners away while a space asks for it. The switch of the user does not move.
    pub fn follow_space(&self, wish: SpaceNotifications) {
        self.center.borrow_mut().follow_space(wish);
        self.follow_banner();
    }

    /// The code received last, and when its pill leaves the bar.
    pub fn code_pill(&self) -> Option<(LivePill, Instant)> {
        self.center.borrow().code_pill(Instant::now())
    }

    pub fn copy_latest_code(&self) {
        let latest = self.center.borrow().latest_code().cloned();
        if let Some(notice) = latest {
            self.copy_code(&notice);
        }
    }

    pub fn is_quiet(&self) -> bool {
        self.center.borrow().is_quiet()
    }

    pub fn toggle_quiet(&self) {
        self.preferences
            .change(|settings| settings.do_not_disturb = settings.do_not_disturb.toggled());
        self.follow_quiet();
    }

    pub fn access(&self) -> Option<NotificationAccess> {
        self.center.borrow().access()
    }

    /// The notices to list, by app, the newest last.
    pub fn notices(&self) -> Vec<Notice> {
        self.center.borrow().notices()
    }

    pub fn undo_state(&self) -> Undo {
        self.center.borrow().undo_state()
    }

    /// The notice whose code is on the clipboard.
    pub fn copied(&self) -> Option<ToastId> {
        self.center.borrow().copied()
    }

    pub fn mark_seen(&self) {
        self.center.borrow_mut().mark_seen();
    }

    /// The permission may have changed in the settings of Windows since the last look.
    pub fn check_access(&self) {
        self.request(Request::Follow(self.wanted()));
    }

    fn wanted(&self) -> Wanted {
        Wanted {
            follow: self.switch.get(),
            hold: self.preferences.get().hold_windows_banners,
        }
    }

    pub fn ask_access(&self) {
        self.request(Request::Ask);
    }

    pub fn open_windows_settings(&self) {
        self.request(Request::OpenWindowsSettings);
    }

    /// Opens the app of a notice. Windows lets no program follow the link inside a notification.
    pub fn open(&self, notice: &Notice) {
        if let Some(app) = &notice.app {
            self.request(Request::OpenApp(app.clone()));
        }
    }

    pub fn dismiss(&self, notice: ToastId) {
        self.request(Request::Dismiss(notice));
    }

    pub fn copy_code(&self, notice: &Notice) {
        if let Some(code) = &notice.code {
            self.request(Request::Copy(notice.id, code.clone()));
        }
    }

    pub fn clear_all(&self) {
        let cleared = self.center.borrow_mut().clear_all();
        self.request(Request::Clear(cleared));
    }

    pub fn undo(&self) {
        self.center.borrow_mut().undo();
        self.request(Request::Undo);
    }

    /// The worker gives the rhythm of the banner, and only while there is one.
    fn follow_banner(&self) {
        let has_banner = self.banner().is_some();
        if self.is_ticking.replace(has_banner) != has_banner {
            self.request(Request::Tick(has_banner));
        }
    }

    fn request(&self, request: Request) {
        if !self.worker.send(request) {
            eprintln!("ledge: the notifications stopped");
        }
    }
}
