//! Asks GitHub, downloads, and hands over to the new version.

use std::{
    env, fs, io, ops::ControlFlow, path::PathBuf, rc::Rc, sync::mpsc::Receiver, time::Duration,
};

use ledge_core::switch::Switch;
use ledge_net::{
    Error, SecureUrl,
    updates::{GITHUB_API_URL, Progress, Release, Repository, UpdateClient, UpdateStatus, Version},
};
use ledge_win::shell;

use super::{Trouble, UpdateState, install, token};
use crate::{
    bar::Percent,
    worker::{Reporter, Wake, wait},
};

/// The start of Ledge has better things to do.
const FIRST_CHECK: Duration = Duration::from_secs(30);
const PERIOD: Duration = Duration::from_hours(12);
const OWNER: &str = "Neotoxic-off";
const NAME: &str = "Ledge";

pub enum Request {
    /// Whether Ledge looks for new versions by itself.
    Follow(Switch),
    Check,
    Download,
    Cancel,
    Install,
}

/// Like the state of the interface, which shares its release instead of copying it.
pub enum Update {
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Percent),
    Ready(Release),
    Failed(Trouble),
}

impl From<Update> for UpdateState {
    fn from(update: Update) -> Self {
        match update {
            Update::Checking => Self::Checking,
            Update::UpToDate => Self::UpToDate,
            Update::Available(release) => Self::Available(Rc::new(release)),
            Update::Downloading(progress) => Self::Downloading(progress),
            Update::Ready(release) => Self::Ready(Rc::new(release)),
            Update::Failed(trouble) => Self::Failed(trouble),
        }
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::RepositoryAccessNeeded | Error::LoginRefused(_) => Self::AccessNeeded,
            Error::NotInstallable(_) => Self::NotInstallable,
            Error::Corrupted(_) => Self::Damaged,
            Error::Io(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                Self::NotInstalled
            }
            _ => Self::Unreachable,
        }
    }
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    let mut updater = Updater {
        switch: Switch::Off,
        found: None,
        requests,
        reporter,
    };
    let mut period = FIRST_CHECK;
    loop {
        let is_heard = match wait(requests, updater.period_after(period)) {
            Wake::Timeout => {
                // This version has run well for a while: the one it replaced is no longer needed.
                install::clean_up();
                updater.check_alone()
            }
            Wake::Request(Request::Check) => updater.check(),
            Wake::Request(Request::Download) => updater.download(),
            Wake::Request(Request::Install) => updater.install(),
            Wake::Request(Request::Follow(wanted)) => {
                updater.switch = wanted;
                continue;
            }
            Wake::Request(Request::Cancel) => true,
            Wake::Closed => return,
        };
        if !is_heard {
            return;
        }
        period = PERIOD;
    }
}

struct Updater<'a> {
    /// Whether Ledge looks for new versions by itself.
    switch: Switch,
    found: Option<Found>,
    requests: &'a Receiver<Request>,
    reporter: &'a Reporter<Update>,
}

struct Found {
    client: UpdateClient,
    release: Release,
    /// Where the verified program is, once it is here.
    program: Option<PathBuf>,
}

impl Updater<'_> {
    /// The first wait always ends, to clean up after an update.
    fn period_after(&self, period: Duration) -> Option<Duration> {
        (self.switch.is_on() || period == FIRST_CHECK).then_some(period)
    }

    /// Checks without being asked. What was found stays valid until the user answers.
    fn check_alone(&mut self) -> bool {
        !self.switch.is_on() || self.found.is_some() || self.check()
    }

    /// Returns false when nobody listens any more, like the methods below.
    fn check(&mut self) -> bool {
        self.found = None;
        if !self.reporter.report(Update::Checking) {
            return false;
        }
        let update = match look() {
            Ok(None) => Update::UpToDate,
            Ok(Some(found)) => {
                let release = found.release.clone();
                self.found = Some(found);
                Update::Available(release)
            }
            Err(error) => failure(error),
        };
        self.reporter.report(update)
    }

    fn download(&mut self) -> bool {
        let Some(found) = &mut self.found else {
            return true;
        };
        let (requests, reporter) = (self.requests, self.reporter);
        let mut shown = None;
        let switch = &mut self.switch;
        let on_progress = |progress: Progress| {
            let is_cancelled = requests.try_iter().any(|request| {
                if let Request::Follow(wanted) = request {
                    *switch = wanted;
                }
                matches!(request, Request::Cancel)
            });
            let latest = Percent::of_total(progress.received.0, progress.total.0);
            if is_cancelled {
                return ControlFlow::Break(());
            }
            if shown.replace(latest) != Some(latest) {
                reporter.report(Update::Downloading(latest));
            }
            ControlFlow::Continue(())
        };
        let folder = own_folder();
        let downloaded = folder
            .map_err(Error::from)
            .and_then(|folder| found.client.download(&found.release, &folder, on_progress));
        let update = match downloaded {
            Ok(program) => {
                found.program = Some(program);
                Update::Ready(found.release.clone())
            }
            Err(Error::Cancelled) => Update::Available(found.release.clone()),
            Err(error) => {
                // The next check starts again from nothing.
                self.found = None;
                failure(error)
            }
        };
        reporter.report(update)
    }

    fn install(&mut self) -> bool {
        let program = self.found.as_ref().and_then(|found| found.program.as_ref());
        let Some(program) = program else {
            return true;
        };
        if let Err(error) = install::install(program) {
            eprintln!("ledge: cannot install the new version: {error}");
            // The verified file is not needed: it can be downloaded again.
            let _removed = fs::remove_file(program);
            self.found = None;
            return self.reporter.report(Update::Failed(Trouble::NotInstalled));
        }
        if let Err(error) = shell::request_close() {
            eprintln!("ledge: close Ledge to finish the update: {error}");
        }
        true
    }
}

/// Reads the repository of Ledge, with the token of the user when there is one.
pub fn repository_client() -> ledge_net::Result<UpdateClient> {
    let running = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let service = SecureUrl::parse(GITHUB_API_URL)?;
    let client = UpdateClient::new(service, Repository::new(OWNER, NAME)?, running);
    Ok(match token() {
        Some(token) => client.with_token(token),
        None => client,
    })
}

/// `None` when this version is the latest.
fn look() -> ledge_net::Result<Option<Found>> {
    let mut client = repository_client()?;
    Ok(match client.check()? {
        UpdateStatus::UpToDate => None,
        UpdateStatus::Available(release) => Some(Found {
            client,
            release,
            program: None,
        }),
    })
}

fn failure(error: Error) -> Update {
    eprintln!("ledge: update: {error}");
    Update::Failed(error.into())
}

/// A file can be renamed into place only from the same volume.
fn own_folder() -> io::Result<PathBuf> {
    let program = env::current_exe()?;
    let folder = program.parent().ok_or(io::ErrorKind::NotFound)?;
    Ok(folder.to_owned())
}
