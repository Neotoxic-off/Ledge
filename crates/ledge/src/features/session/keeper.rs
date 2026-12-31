//! The thread that saves the session and finds the one before.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

use jiff::{ZonedDateTime, civil::DateTime};
use ledge_core::{
    spaces::{SavedWindow, Session, SignIn, Target},
    store::{load_or_back_up, save_json},
};
use ledge_win::process::SignInId;

use crate::{
    features::placement::{Catalogue, Display, app_of, capture, displays},
    worker::{Reporter, Wake, wait},
};

const CURRENT_FILE: &str = "session.json";
/// The session before this sign-in, until the user answers.
const PREVIOUS_FILE: &str = "session-previous.json";
/// The changes have settled after this time without a new one.
const QUIET: Duration = Duration::from_secs(2);
const PACE: Duration = Duration::from_secs(10);

pub enum Request {
    /// A window opened, closed or moved.
    Changed,
    /// Windows is about to close the windows. Answers once they are saved.
    SaveLast(Sender<()>),
    /// The windows stay open after all.
    GoOn,
    Answered,
}

/// The last session, ready to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub saved_at: DateTime,
    /// Those that can open first.
    pub windows: Vec<Offered>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub window: SavedWindow,
    pub name: String,
    /// Such as "Screen 2".
    pub screen: String,
    pub presence: Presence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Presence {
    Installed,
    Missing,
}

impl Offer {
    /// The question in the bar.
    pub fn question(&self) -> String {
        match self
            .windows
            .iter()
            .filter(|window| window.can_open())
            .count()
        {
            1 => "Restore 1 window?".to_owned(),
            count => format!("Restore {count} windows?"),
        }
    }
}

impl Offered {
    pub fn can_open(&self) -> bool {
        self.presence == Presence::Installed
    }
}

/// Whether the windows may be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watch {
    Open,
    /// Windows is closing them one after the other.
    Closing,
}

pub struct Keeper {
    current: PathBuf,
    previous: PathBuf,
    sign_in: SignIn,
    catalogue: Catalogue,
    saved: Vec<SavedWindow>,
    saved_at: Option<Instant>,
    /// The last change that is not saved.
    changed_at: Option<Instant>,
    watch: Watch,
}

impl Keeper {
    pub fn new(folder: &Path, sign_in: SignInId) -> Self {
        Self {
            current: folder.join(CURRENT_FILE),
            previous: folder.join(PREVIOUS_FILE),
            sign_in: SignIn(sign_in.0),
            catalogue: Catalogue::default(),
            saved: Vec::new(),
            saved_at: None,
            changed_at: None,
            watch: Watch::Open,
        }
    }

    pub fn run(mut self, requests: &Receiver<Request>, reporter: &Reporter<Offer>) {
        self.catalogue = Catalogue::read();
        match self.find_previous() {
            Ok(session) => {
                let offer = session.map(|session| self.offer(session));
                // Nothing to ask when every app is gone.
                let offer = offer.filter(|offer| offer.windows.iter().any(Offered::can_open));
                if offer.is_some_and(|offer| !reporter.report(offer)) {
                    return;
                }
            }
            Err(error) => {
                // Saving would lose the session that could not be read or set aside.
                eprintln!("ledge: the open windows will not be saved: {error}");
                return;
            }
        }
        loop {
            match wait(requests, self.delay(Instant::now())) {
                Wake::Request(request) => self.take(request),
                Wake::Timeout => self.save(),
                Wake::Closed => return,
            }
        }
    }

    fn take(&mut self, request: Request) {
        match request {
            Request::Changed if self.watch == Watch::Open => {
                self.changed_at = Some(Instant::now());
            }
            Request::Changed => {}
            Request::SaveLast(done) => {
                if self.watch == Watch::Open {
                    self.save();
                    self.watch = Watch::Closing;
                }
                // The interface may have stopped waiting.
                let _is_heard = done.send(());
            }
            Request::GoOn => {
                self.watch = Watch::Open;
                self.changed_at = Some(Instant::now());
            }
            Request::Answered => self.forget_previous(),
        }
    }

    /// How long to wait before saving; `None` when there is nothing to save.
    fn delay(&self, now: Instant) -> Option<Duration> {
        let settled = self.changed_at? + QUIET;
        let paced = self.saved_at.map_or(settled, |last| last + PACE);
        Some(settled.max(paced).saturating_duration_since(now))
    }

    fn save(&mut self) {
        self.changed_at = None;
        let windows = match capture(&self.catalogue, &displays()) {
            Ok(windows) => windows,
            Err(error) => {
                eprintln!("ledge: cannot read the open windows: {error}");
                return;
            }
        };
        if windows == self.saved {
            return;
        }
        let session = Session {
            saved_at: ZonedDateTime::now().datetime(),
            sign_in: self.sign_in,
            windows,
        };
        self.saved_at = Some(Instant::now());
        match save_json(&self.current, &session) {
            Ok(()) => self.saved = session.windows,
            Err(error) => eprintln!("ledge: cannot save the open windows: {error}"),
        }
    }

    /// The session before this sign-in. It moves to its own file, since the current one replaces
    /// it soon.
    fn find_previous(&self) -> Result<Option<Session>, ledge_core::store::StoreError> {
        let is_offered = |session: &Session| session.can_be_offered(self.sign_in);
        let last = load_or_back_up(&self.current)?.filter(is_offered);
        if let Some(session) = last {
            save_json(&self.previous, &session)?;
            return Ok(Some(session));
        }
        // Ledge restarted before the user answered.
        Ok(load_or_back_up(&self.previous)?.filter(is_offered))
    }

    fn forget_previous(&self) {
        match fs::remove_file(&self.previous) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                eprintln!("ledge: cannot forget the last session: {error}");
            }
            _ => {}
        }
    }

    fn offer(&self, session: Session) -> Offer {
        let displays = displays();
        let mut windows: Vec<Offered> = session
            .windows
            .into_iter()
            .map(|window| self.offered(window, &displays))
            .collect();
        windows.sort_by_key(|offered| offered.presence);
        Offer {
            saved_at: session.saved_at,
            windows,
        }
    }

    fn offered(&self, window: SavedWindow, displays: &[Display]) -> Offered {
        let name = match &window.target {
            Target::App { id, .. } => self.catalogue.name(id),
            Target::WebPage { url } => url.host().to_owned(),
        };
        // A window without its screen goes to the first one.
        let screen = displays
            .iter()
            .position(|display| display.screen.monitor == window.placement.monitor)
            .unwrap_or(0);
        let is_here = app_of(&window.target).is_none_or(|app| self.catalogue.is_installed(app));
        Offered {
            name,
            screen: format!("Screen {}", screen + 1),
            presence: if is_here {
                Presence::Installed
            } else {
                Presence::Missing
            },
            window,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keeper() -> Keeper {
        Keeper::new(Path::new("nowhere"), SignInId(1))
    }

    #[test]
    fn nothing_wakes_the_thread_at_rest() {
        assert_eq!(keeper().delay(Instant::now()), None);
    }

    #[test]
    fn a_save_waits_for_the_changes_to_settle_and_for_the_pace() {
        let now = Instant::now();
        let mut keeper = keeper();
        keeper.changed_at = Some(now);
        assert_eq!(keeper.delay(now), Some(QUIET));
        assert_eq!(keeper.delay(now + QUIET * 2), Some(Duration::ZERO));
        keeper.saved_at = Some(now);
        assert_eq!(keeper.delay(now), Some(PACE));
    }

    #[test]
    fn the_windows_that_close_with_the_session_are_ignored() {
        let mut keeper = keeper();
        keeper.watch = Watch::Closing;
        keeper.take(Request::Changed);
        assert_eq!(keeper.changed_at, None);
        keeper.take(Request::GoOn);
        assert!(keeper.changed_at.is_some());
    }
}
