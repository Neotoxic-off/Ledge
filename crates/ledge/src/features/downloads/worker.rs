//! Keeps the list of downloads up to date.

use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

use ledge_core::{downloads::DownloadId, switch::Switch};
use ledge_net::{
    Order, Transfer, TransferId,
    browser::{OrderAnswer, send_order},
};
use ledge_win::{
    apps::{LaunchTarget, launch},
    files,
    native_host::Browser,
    pipe::PipeStream,
};

use super::{
    board::{Board, Source},
    browsers, listener,
    orders::{Row, Stage},
    poller::{Poller, Problem},
    settings::DownloadSettings,
};
use crate::worker::{Reporter, Wake, wait};

const ACTIVE_PERIOD: Duration = Duration::from_secs(1);
/// How late a new download may be noticed in a program that does not call Ledge.
const REST_PERIOD: Duration = Duration::from_secs(15);

pub enum Request {
    /// `None` when the user turned the downloads off.
    Configure(Option<DownloadSettings>),
    /// One connection of a browser, and the way to send it orders.
    Connected(u64, PipeStream),
    Received(u64, Vec<Transfer>),
    Answered(u64, OrderAnswer),
    Left(u64),
    Order(DownloadId, Order),
    SetBrowser(Browser, Switch),
    ClearFinished,
    OpenFolder,
}

pub enum Update {
    Downloads(Vec<Row>),
    Problem(Option<Problem>),
    Browsers(Vec<Browser>),
}

pub fn run(
    requests: &Receiver<Request>,
    reporter: &Reporter<Update>,
    own: Sender<Request>,
    folder: &Path,
) {
    let mut keeper = Keeper {
        board: Board::default(),
        poller: Poller::default(),
        browsers: HashMap::new(),
        asked: Instant::now(),
        own: Some(own),
        is_on: false,
        folder,
        reporter,
    };
    loop {
        let is_heard = match wait(requests, keeper.period()) {
            Wake::Request(request) => keeper.handle(request),
            Wake::Timeout => keeper.ask(),
            Wake::Closed => return,
        };
        if !is_heard {
            return;
        }
    }
}

struct Keeper<'a> {
    board: Board,
    poller: Poller,
    browsers: HashMap<u64, PipeStream>,
    /// When the programs were last asked. Browsers that talk all the time must not delay the next.
    asked: Instant,
    /// Given to the thread that listens to the browsers, once.
    own: Option<Sender<Request>>,
    is_on: bool,
    folder: &'a Path,
    reporter: &'a Reporter<Update>,
}

impl Keeper<'_> {
    fn period(&self) -> Option<Duration> {
        let has_errands = self.board.has_errands();
        let period = if has_errands || self.board.must_ask_often() {
            ACTIVE_PERIOD
        } else {
            REST_PERIOD
        };
        (has_errands || self.poller.has_sources())
            .then(|| period.saturating_sub(self.asked.elapsed()))
    }

    /// Returns false when nobody listens any more, like the methods below.
    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Configure(settings) => return self.configure(settings.as_ref()),
            Request::Connected(client, pipe) => {
                self.browsers.insert(client, pipe);
                return true;
            }
            Request::Received(client, transfers) if self.is_on => self.take(client, &transfers),
            Request::Received(..) => return true,
            Request::Answered(client, answer) => {
                self.board.take_answer(client, &answer, Instant::now());
            }
            Request::Left(client) => {
                self.browsers.remove(&client);
                self.take(client, &[]);
            }
            Request::Order(id, order) => return self.order(&id, order),
            Request::ClearFinished => self.board.clear_finished(),
            Request::SetBrowser(browser, switch) => {
                if let Err(error) = browsers::set(browser, switch, self.folder) {
                    eprintln!("ledge: cannot register with the browser: {error:#}");
                }
                return self.report_browsers();
            }
            Request::OpenFolder => {
                open_folder();
                return true;
            }
        }
        self.report_downloads()
    }

    fn take(&mut self, client: u64, transfers: &[Transfer]) {
        self.board
            .take(Source::Browser(client), transfers, Instant::now());
    }

    fn order(&mut self, id: &DownloadId, order: Order) -> bool {
        let started = self.board.start(id, order, Instant::now());
        // Told before a program that is slow to answer.
        if !self.report_downloads() {
            return false;
        }
        let Some((source, target)) = started else {
            return true;
        };
        let stage = match source {
            Source::Browser(client) => self.order_browser(client, &target, order),
            Source::Torrents => self.poller.order_torrent(&target, order),
            Source::Steam => Stage::Refused,
        };
        self.board.answer(id, order, stage, Instant::now());
        self.report_downloads()
    }

    /// The answer comes later, as a message of the extension.
    fn order_browser(&mut self, client: u64, id: &TransferId, order: Order) -> Stage {
        let Some(pipe) = self.browsers.get_mut(&client) else {
            return Stage::NoAnswer;
        };
        if let Err(error) = send_order(pipe, id, order) {
            eprintln!("ledge: cannot send an order to a browser: {error}");
            // The message may be cut, so nothing can follow it.
            self.browsers.remove(&client);
            return Stage::NoAnswer;
        }
        Stage::Sent
    }

    fn configure(&mut self, settings: Option<&DownloadSettings>) -> bool {
        self.is_on = settings.is_some();
        self.board = Board::default();
        self.poller = settings.map(Poller::new).unwrap_or_default();
        if self.is_on
            && let Some(own) = self.own.take()
            && let Err(error) = listener::start(own)
        {
            eprintln!("ledge: cannot listen to the browsers: {error}");
        }
        self.report_browsers() && self.report_downloads() && self.ask()
    }

    fn ask(&mut self) -> bool {
        let was_empty = self.board.is_empty();
        let problem = self.poller.problem;
        let now = Instant::now();
        self.asked = now;
        self.board.take(Source::Steam, &self.poller.steam(now), now);
        self.board
            .take(Source::Torrents, &self.poller.torrents(), Instant::now());
        // At rest the interface sleeps too.
        let is_quiet = was_empty && self.board.is_empty();
        (self.poller.problem == problem
            || self.reporter.report(Update::Problem(self.poller.problem)))
            && (is_quiet || self.report_downloads())
    }

    fn report_downloads(&self) -> bool {
        self.reporter.report(Update::Downloads(self.board.rows()))
    }

    fn report_browsers(&self) -> bool {
        self.reporter
            .report(Update::Browsers(browsers::registered()))
    }
}

fn open_folder() {
    let opened = files::downloads_folder().and_then(|path| {
        launch(LaunchTarget::File {
            path: &path,
            arguments: &[],
        })
    });
    if let Err(error) = opened {
        eprintln!("ledge: cannot open the downloads folder: {error}");
    }
}
