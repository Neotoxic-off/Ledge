//! Downloads of the browsers, of Steam and of torrent programs, in one list.

mod board;
mod browsers;
mod listener;
mod orders;
mod poller;
mod row;
mod settings;
mod sources_page;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    path::Path,
    time::Instant,
};

use ledge_core::{
    downloads::{DownloadId, State, ring},
    switch::Switch,
};
use ledge_net::Order;
use ledge_win::{
    credentials::{self, Credential, CredentialName},
    native_host::Browser,
    shell::Waker,
};

use crate::{
    bar::{LivePill, Percent, Picture},
    features::PanelKind,
    kept::Kept,
    worker::Worker,
};
use orders::{Row, Stage};
use poller::Problem;
pub use settings::DownloadSettings;
use settings::TorrentSource;
pub use view::DownloadsView;
use worker::{Request, Update};

const SETTINGS_FILE: &str = "downloads.json";
const PILL_WIDTH: f32 = 220.0;
pub const DOWNLOAD_ICON: char = '\u{E896}';

pub struct Downloads {
    worker: Worker<Request, Update>,
    settings: Kept<DownloadSettings>,
    state: RefCell<DownloadState>,
    switch: Cell<Switch>,
    revision: Cell<u64>,
}

/// What the worker last reported.
#[derive(Default)]
struct DownloadState {
    rows: Vec<Row>,
    problem: Option<Problem>,
    /// The browsers that may talk to Ledge.
    browsers: Vec<Browser>,
}

impl Downloads {
    /// `folder` receives the settings, and the files that tell the browsers where Ledge is.
    pub fn start(waker: Waker, folder: &Path) -> Self {
        let settings = Kept::in_file(folder.join(SETTINGS_FILE));
        let folder = folder.to_owned();
        let run = move |requests: &_, reporter: &_, own| {
            worker::run(requests, reporter, own, &folder);
        };
        Self {
            worker: Worker::start_linked("downloads", waker, run),
            settings,
            state: RefCell::default(),
            switch: Cell::new(Switch::Off),
            revision: Cell::new(0),
        }
    }

    /// Applies the setting, when it changed.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch {
            self.configure();
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            self.revision.set(self.revision.get() + 1);
            let mut state = self.state.borrow_mut();
            match update {
                Update::Downloads(rows) => state.rows = rows,
                Update::Problem(problem) => state.problem = problem,
                Update::Browsers(browsers) => state.browsers = browsers,
            }
        }
    }

    pub fn pill(&self) -> Option<LivePill> {
        let state = self.state.borrow();
        let downloads = state.rows.iter().map(|row| &row.download);
        let mut active = downloads
            .clone()
            .filter(|download| download.state == State::Active);
        let first = active.next()?;
        let title = match active.count() {
            0 => first.name.clone(),
            others => format!("{} downloads", others + 1),
        };
        let progress = ring(downloads).and_then(|ring| ring.progress);
        Some(LivePill {
            panel: PanelKind::Downloads,
            subject: "Downloads",
            picture: Picture::Glyph(DOWNLOAD_ICON),
            title,
            progress: progress.map(|part| Percent::of(part.get())),
            width: PILL_WIDTH,
        })
    }

    fn set_steam(&self, switch: Switch) {
        self.settings.change(|settings| settings.steam = switch);
        self.configure();
    }

    /// The login stays in the Credential Manager.
    fn set_torrents(
        &self,
        source: Option<TorrentSource>,
        login: &LoginChange,
    ) -> ledge_win::Result<()> {
        match login {
            LoginChange::Keep => {}
            LoginChange::Replace(login) => credentials::write(&torrent_login(), login)?,
            LoginChange::Remove => credentials::delete(&torrent_login())?,
        }
        self.settings.change(|settings| settings.torrents = source);
        self.configure();
        Ok(())
    }

    fn set_browser(&self, browser: Browser, switch: Switch) {
        self.worker.request(Request::SetBrowser(browser, switch));
    }

    /// The row tells it at once, before the worker is free to send it.
    fn order(&self, id: &DownloadId, order: Order) {
        let mut state = self.state.borrow_mut();
        let mut rows = state.rows.iter_mut();
        let Some(row) = rows.find(|row| row.download.id == *id) else {
            return;
        };
        let now = Instant::now();
        if row.start(order, now) && !self.worker.send(Request::Order(id.clone(), order)) {
            row.answer(order, Stage::NoAnswer, now);
        }
    }

    fn clear_finished(&self) {
        self.worker.request(Request::ClearFinished);
    }

    fn open_folder(&self) {
        self.worker.request(Request::OpenFolder);
    }

    fn configure(&self) {
        let settings = self.settings.get().clone();
        let sources = self.switch.get().is_on().then_some(settings);
        self.worker.request(Request::Configure(sources));
    }
}

/// What saving the torrent program does to the stored login.
enum LoginChange {
    Keep,
    Replace(Credential),
    Remove,
}

fn torrent_login() -> CredentialName {
    CredentialName("downloads/torrents".to_owned())
}
