//! The windows that were open: saved in the background, offered after the next sign-in.

mod keeper;
mod view;

use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use ledge_core::settings::SessionRestore;
use ledge_win::{
    process,
    shell::{SessionEnd, Waker, on_session_end},
    windows_list::{self, WindowChange, WindowWatcher},
};

use super::placement::{Opener, Opening};
use crate::{
    preferences::Preferences,
    worker::{Reporter, Worker},
};
use keeper::{Keeper, Request};
pub use keeper::{Offer, Offered};
pub use view::SessionView;

/// Windows ends a program that makes it wait for more than five seconds.
const LAST_SAVE: Duration = Duration::from_secs(2);

pub struct Session {
    preferences: Rc<Preferences>,
    opener: Rc<Opener>,
    keeper: Rc<Worker<Request, Offer>>,
    /// `None` once the user answered.
    offer: RefCell<Option<Rc<Offer>>>,
    _watcher: WindowWatcher,
}

impl Session {
    pub fn start(
        folder: &Path,
        waker: Waker,
        preferences: &Rc<Preferences>,
        opener: &Rc<Opener>,
    ) -> anyhow::Result<Self> {
        let saver = Keeper::new(folder, process::sign_in()?);
        let work = move |requests: &Receiver<Request>, reporter: &Reporter<Offer>| {
            saver.run(requests, reporter);
        };
        let keeper = Rc::new(Worker::start("session", waker, work));
        // It looks for the last session before any request.
        keeper.begin()?;
        save_at_the_end(Rc::clone(&keeper), Rc::clone(preferences))?;
        Ok(Self {
            _watcher: watch(Rc::clone(&keeper), Rc::clone(preferences))?,
            preferences: Rc::clone(preferences),
            opener: Rc::clone(opener),
            keeper,
            offer: RefCell::default(),
        })
    }

    pub fn poll(&self) {
        let Some(offer) = self.keeper.updates().last() else {
            return;
        };
        self.offer.replace(Some(Rc::new(offer)));
        let choice = self.preferences.get().session_restore;
        match choice {
            SessionRestore::Ask => {}
            SessionRestore::Always => self.restore_all(),
            SessionRestore::Never => self.dismiss(),
        }
    }

    /// The last session, until the user answers.
    pub fn offer(&self) -> Option<Rc<Offer>> {
        self.offer.borrow().clone()
    }

    /// Opens every window that can be. Does nothing without an offer.
    pub fn restore_all(&self) {
        if let Some(offer) = self.offer() {
            self.restore(offer.windows.iter().filter(|window| window.can_open()));
        }
    }

    pub fn restore<'a>(&self, windows: impl Iterator<Item = &'a Offered>) {
        self.opener.open(Opening {
            name: "Last session".to_owned(),
            windows: windows.map(|offered| offered.window.clone()).collect(),
        });
        self.dismiss();
    }

    /// The question is answered: it does not come back.
    pub fn dismiss(&self) {
        self.offer.replace(None);
        // A stopped thread has already said why.
        let _is_heard = self.keeper.send(Request::Answered);
    }
}

fn is_kept(preferences: &Preferences) -> bool {
    preferences.get().session_restore != SessionRestore::Never
}

fn watch(
    keeper: Rc<Worker<Request, Offer>>,
    preferences: Rc<Preferences>,
) -> ledge_win::Result<WindowWatcher> {
    windows_list::watch(move |change| {
        let is_layout = !matches!(
            change,
            WindowChange::Focused(_) | WindowChange::Renamed(_) | WindowChange::MoveStarted(_)
        );
        if is_layout && is_kept(&preferences) {
            // A stopped thread has already said why.
            let _is_heard = keeper.send(Request::Changed);
        }
    })
}

/// Saves while the windows are still open, then keeps what is saved while they close.
fn save_at_the_end(
    keeper: Rc<Worker<Request, Offer>>,
    preferences: Rc<Preferences>,
) -> ledge_win::Result<()> {
    on_session_end(move |end| {
        if !is_kept(&preferences) {
            return;
        }
        match end {
            SessionEnd::Asked => {
                let (sender, saved) = mpsc::channel();
                if keeper.send(Request::SaveLast(sender)) {
                    // The former save remains when this one is too slow.
                    let _is_saved = saved.recv_timeout(LAST_SAVE);
                }
            }
            SessionEnd::Cancelled => {
                // A stopped thread has already said why.
                let _is_heard = keeper.send(Request::GoOn);
            }
        }
    })
}
