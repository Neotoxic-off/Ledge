//! Follows the notifications of Windows and acts on them, away from the interface.

use std::{
    path::Path,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use ledge_core::{login_code::LoginCode, switch::Switch};
use ledge_win::{
    Result,
    apps::{AppId, LaunchTarget, launch},
    banners, clipboard,
    notifications::{self, NotificationAccess, NotificationWatcher, ToastChange, ToastId},
};

use super::Notice;
use crate::worker::{Reporter, Wake, wait};

const SETTINGS_PAGE: &str = "ms-settings:privacy-notifications";
const BANNERS_PAGE: &str = "ms-settings:notifications";
const TICK: Duration = Duration::from_millis(100);
/// How long "Clear all" can be taken back.
const UNDO: Duration = Duration::from_secs(5);
const CODE_LIFETIME: Duration = Duration::from_secs(60);

/// The switches of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub follow: Switch,
    /// Hold the banners of Windows while Ledge shows its own.
    pub hold: Switch,
}

pub enum Request {
    Follow(Wanted),
    /// The user has just asked to hold the banners: they must know if Windows refuses.
    CheckHold,
    /// Asks the user for the permission.
    Ask,
    OpenWindowsSettings,
    OpenApp(AppId),
    Dismiss(ToastId),
    Copy(ToastId, LoginCode),
    Clear(Vec<ToastId>),
    Undo,
    /// Reports often while a banner is shown.
    Tick(bool),
}

pub enum Update {
    Access(NotificationAccess),
    Listed(Vec<Notice>),
    Added(Notice),
    Removed(ToastId),
    ClearDone,
    Copied(ToastId),
    /// Windows keeps showing its banners.
    HoldRefused,
    Tick,
}

/// Notifications to remove when the time to undo is over.
struct Clearing {
    due: Instant,
    toasts: Vec<ToastId>,
}

struct Session<'a> {
    reporter: &'a Reporter<Update>,
    watcher: Option<NotificationWatcher>,
    clearing: Option<Clearing>,
    is_ticking: bool,
    journal: &'a Path,
    /// The switches received last.
    wanted: Wanted,
    /// What was last asked of Windows with success. It is asked once: the user may then turn "Do not
    /// disturb" of Windows off, and that stays.
    is_holding: Option<bool>,
}

/// Nothing is removed when Ledge closes before the undo is over.
pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>, journal: &Path) {
    let mut session = Session {
        reporter,
        watcher: None,
        clearing: None,
        is_ticking: false,
        journal,
        wanted: Wanted {
            follow: Switch::Off,
            hold: Switch::Off,
        },
        is_holding: None,
    };
    loop {
        let outcome = match wait(requests, session.period(Instant::now())) {
            Wake::Request(request) => session.answer(request),
            Wake::Timeout => Ok(()),
            Wake::Closed => return,
        };
        if let Err(error) = outcome.and_then(|()| session.finish_clearing(Instant::now())) {
            eprintln!("ledge: a notification request failed: {error}");
        }
        if session.is_ticking && !reporter.report(Update::Tick) {
            return;
        }
    }
}

impl Session<'_> {
    fn period(&self, now: Instant) -> Option<Duration> {
        let clearing = self
            .clearing
            .as_ref()
            .map(|clearing| clearing.due.saturating_duration_since(now));
        let tick = self.is_ticking.then_some(TICK);
        clearing.into_iter().chain(tick).min()
    }

    fn answer(&mut self, request: Request) -> Result<()> {
        match request {
            Request::Follow(wanted) => {
                self.wanted = wanted;
                self.follow(notifications::access()?)
            }
            Request::CheckHold => self.check_hold(),
            Request::Ask => {
                self.wanted.follow = Switch::On;
                self.follow(notifications::request_access()?)
            }
            Request::OpenWindowsSettings => launch(LaunchTarget::Link(SETTINGS_PAGE)),
            Request::OpenApp(app) => launch(LaunchTarget::App {
                id: &app,
                arguments: &[],
            }),
            Request::Dismiss(toast) => self.remove(toast),
            Request::Copy(toast, code) => {
                clipboard::set_secret(code.as_str(), CODE_LIFETIME)?;
                self.report(Update::Copied(toast));
                Ok(())
            }
            Request::Clear(toasts) => {
                let due = Instant::now() + UNDO;
                self.clearing = Some(Clearing { due, toasts });
                Ok(())
            }
            Request::Undo => {
                self.clearing = None;
                Ok(())
            }
            Request::Tick(is_ticking) => {
                self.is_ticking = is_ticking;
                Ok(())
            }
        }
    }

    fn follow(&mut self, access: NotificationAccess) -> Result<()> {
        let watched = self.watch(access);
        // Without the notifications, Ledge has no banner to show instead.
        let must_hold = self.wanted.hold.is_on() && self.watcher.is_some();
        watched.and(self.hold(must_hold))
    }

    fn hold(&mut self, must_hold: bool) -> Result<()> {
        if self.is_holding == Some(must_hold) {
            return Ok(());
        }
        self.is_holding = None;
        if must_hold {
            banners::hold(self.journal)?;
        } else {
            banners::give_back(self.journal)?;
        }
        self.is_holding = Some(must_hold);
        Ok(())
    }

    fn check_hold(&mut self) -> Result<()> {
        if self.is_holding.is_some() {
            return Ok(());
        }
        self.wanted.hold = Switch::Off;
        self.report(Update::HoldRefused);
        launch(LaunchTarget::Link(BANNERS_PAGE))
    }

    fn watch(&mut self, access: NotificationAccess) -> Result<()> {
        self.report(Update::Access(access));
        let must_follow = self.wanted.follow.is_on() && access == NotificationAccess::Allowed;
        if must_follow == self.watcher.is_some() {
            return Ok(());
        }
        self.watcher = None;
        if !must_follow {
            self.report(Update::Listed(Vec::new()));
            return Ok(());
        }
        let reporter = self.reporter.clone();
        self.watcher = Some(notifications::watch(move |change| {
            let update = match change {
                ToastChange::Added(toast) => Update::Added(toast.into()),
                ToastChange::Removed(toast) => Update::Removed(toast),
            };
            // Nobody listens any more once Ledge is closing.
            let _is_heard = reporter.report(update);
        })?);
        let known = notifications::list()?;
        self.report(Update::Listed(
            known.into_iter().map(Notice::from).collect(),
        ));
        Ok(())
    }

    fn finish_clearing(&mut self, now: Instant) -> Result<()> {
        let Some(clearing) = self.clearing.take_if(|clearing| clearing.due <= now) else {
            return Ok(());
        };
        // One that fails does not keep the others.
        let outcomes: Vec<Result<()>> = clearing
            .toasts
            .into_iter()
            .map(|toast| self.remove(toast))
            .collect();
        self.report(Update::ClearDone);
        outcomes.into_iter().collect()
    }

    fn remove(&self, toast: ToastId) -> Result<()> {
        notifications::remove(toast)?;
        self.report(Update::Removed(toast));
        Ok(())
    }

    fn report(&self, update: Update) {
        // The loop ends by itself when nobody listens.
        let _is_heard = self.reporter.report(update);
    }
}
