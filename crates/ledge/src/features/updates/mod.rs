//! New versions of Ledge: found by itself, downloaded and installed only after a click.

mod install;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use ledge_core::switch::Switch;
use ledge_net::{Secret, updates::Release};
use ledge_win::{
    credentials::{self, Credential, CredentialName},
    shell::Waker,
};

use crate::{bar::Percent, worker::Worker};
pub use install::RESTARTED;
pub use view::UpdatesView;
use worker::Request;
pub use worker::repository_client;

pub const UPDATE_ICON: char = '\u{E895}';

/// Where Ledge is on the way to its next version.
#[derive(Clone, Default)]
enum UpdateState {
    /// Nothing was asked yet.
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available(Rc<Release>),
    Downloading(Percent),
    /// The file is verified and next to Ledge.
    Ready(Rc<Release>),
    Failed(Trouble),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// The repository is private: a token is needed.
    AccessNeeded,
    Unreachable,
    /// The release has no program that can be verified.
    NotInstallable,
    /// The bytes are not the announced ones.
    Damaged,
    /// The folder of Ledge cannot be written.
    NotInstalled,
}

pub struct Updates {
    worker: Worker<Request, worker::Update>,
    state: RefCell<UpdateState>,
    revision: Cell<u64>,
    /// The switch of the settings, as last applied.
    switch: Cell<Switch>,
}

impl Updates {
    /// The first check happens a little after the start, the others twice a day.
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("updates", waker, worker::run),
            state: RefCell::default(),
            revision: Cell::new(0),
            switch: Cell::new(Switch::Off),
        }
    }

    /// Applies the switch of the settings. Without it Ledge asks GitHub only after a click.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch {
            self.worker.request(Request::Follow(switch));
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            self.revision.set(self.revision.get() + 1);
            self.state.replace(update.into());
        }
    }

    /// What the bar announces, or `None` when the user has nothing to do.
    pub fn news(&self) -> Option<&'static str> {
        match &*self.state.borrow() {
            UpdateState::Available(_) | UpdateState::Ready(_) => Some("Update available"),
            UpdateState::Downloading(_) => Some("Update, downloading"),
            UpdateState::Failed(Trouble::AccessNeeded) => Some("Updates need a token"),
            _ => None,
        }
    }

    fn state(&self) -> UpdateState {
        self.state.borrow().clone()
    }

    /// The token only reads the releases of a private repository.
    fn set_token(&self, token: &str) -> ledge_win::Result<()> {
        let credential = Credential {
            user: "github".to_owned(),
            secret: token.to_owned(),
        };
        credentials::write(&token_name(), &credential)?;
        self.worker.request(Request::Check);
        Ok(())
    }
}

fn token_name() -> CredentialName {
    CredentialName("updates/github".to_owned())
}

fn token() -> Option<Secret> {
    let stored = credentials::read(&token_name()).ok()??;
    Some(Secret::new(stored.secret))
}

impl Trouble {
    const fn sentence(self) -> &'static str {
        match self {
            Self::AccessNeeded => {
                "GitHub does not show the releases of Ledge. If the repository is private, give a token that can read its contents."
            }
            Self::Unreachable => "GitHub does not answer. Ledge tries again later.",
            Self::NotInstallable => {
                "The new version has no file that Ledge can verify, so it was not installed."
            }
            Self::Damaged => "The file is not the one that was announced, so it was deleted.",
            Self::NotInstalled => {
                "Ledge could not replace its own file. The version you use still works."
            }
        }
    }
}
