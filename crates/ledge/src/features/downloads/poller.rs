//! Asks the programs that do not call Ledge by themselves.

use std::time::Instant;

use ledge_net::{
    Error, Login, Order, Secret, Transfer, TransferId, UserName,
    steam::{SteamDownloads, library_folders},
    torrents::{QBittorrent, Transmission},
};
use ledge_win::{credentials, files};

use super::{
    orders::Stage,
    settings::{DownloadSettings, TorrentProgram, TorrentSource},
    torrent_login,
};

/// Why a source has nothing to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The program is closed, or its web interface is off.
    NoAnswer(TorrentProgram),
    /// Asking again could lock the account, so it waits for a new password.
    LoginRefused(TorrentProgram),
    /// Another program uses the address of the web interface.
    NotUnderstood(TorrentProgram),
}

#[derive(Default)]
pub struct Poller {
    steam: Vec<SteamDownloads>,
    torrents: Option<Torrents>,
    pub problem: Option<Problem>,
}

struct Torrents {
    program: TorrentProgram,
    client: Client,
}

enum Client {
    QBittorrent(QBittorrent),
    Transmission(Transmission),
}

impl Poller {
    pub fn new(settings: &DownloadSettings) -> Self {
        Self {
            steam: if settings.steam.is_on() {
                steam_libraries()
            } else {
                Vec::new()
            },
            torrents: settings.torrents.and_then(Torrents::new),
            problem: None,
        }
    }

    pub fn has_sources(&self) -> bool {
        self.torrents.is_some() || !self.steam.is_empty()
    }

    /// A library that disappears, for example with its drive, has no download.
    pub fn steam(&mut self, now: Instant) -> Vec<Transfer> {
        self.steam
            .iter_mut()
            .flat_map(|library| library.poll(now).unwrap_or_default())
            .collect()
    }

    pub fn torrents(&mut self) -> Vec<Transfer> {
        let Some(torrents) = &mut self.torrents else {
            return Vec::new();
        };
        if matches!(self.problem, Some(Problem::LoginRefused(_))) {
            return Vec::new();
        }
        let program = torrents.program;
        let (transfers, problem) = match torrents.client.transfers() {
            Ok(transfers) => (transfers, None),
            Err(Error::LoginRefused(_)) => (Vec::new(), Some(Problem::LoginRefused(program))),
            Err(Error::Http(_) | Error::Io(_) | Error::Closed) => {
                (Vec::new(), Some(Problem::NoAnswer(program)))
            }
            Err(_) => (Vec::new(), Some(Problem::NotUnderstood(program))),
        };
        self.problem = problem;
        transfers
    }

    pub fn order_torrent(&mut self, id: &TransferId, order: Order) -> Stage {
        let Some(torrents) = &mut self.torrents else {
            return Stage::NoAnswer;
        };
        match torrents.client.order(id, order) {
            Ok(()) => Stage::Accepted,
            Err(error) => {
                eprintln!("ledge: the torrent program did not obey: {error}");
                match error {
                    Error::Http(_) | Error::Io(_) | Error::Closed => Stage::NoAnswer,
                    _ => Stage::Refused,
                }
            }
        }
    }
}

fn steam_libraries() -> Vec<SteamDownloads> {
    let folder = files::steam_folder().ok().flatten();
    let libraries = folder.and_then(|steam| library_folders(&steam).ok());
    let libraries = libraries.unwrap_or_default().into_iter();
    libraries.map(SteamDownloads::new).collect()
}

impl Torrents {
    fn new(source: TorrentSource) -> Option<Self> {
        let address = source.address().ok()?;
        let login = credentials::read(&torrent_login())
            .ok()
            .flatten()
            .map(|stored| Login {
                user: UserName::new(stored.user),
                password: Secret::new(stored.secret),
            });
        let client = match source.program {
            TorrentProgram::QBittorrent => Client::QBittorrent(QBittorrent::new(address, login)),
            TorrentProgram::Transmission => Client::Transmission(Transmission::new(address, login)),
        };
        Some(Self {
            program: source.program,
            client,
        })
    }
}

impl Client {
    fn transfers(&mut self) -> ledge_net::Result<Vec<Transfer>> {
        match self {
            Self::QBittorrent(client) => client.transfers(),
            Self::Transmission(client) => client.transfers(),
        }
    }

    fn order(&mut self, id: &TransferId, order: Order) -> ledge_net::Result<()> {
        match self {
            Self::QBittorrent(client) => client.order(id, order),
            Self::Transmission(client) => client.order(id, order),
        }
    }
}
