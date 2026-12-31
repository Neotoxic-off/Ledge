//! Listens to the media sessions of Windows.

use std::{
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

use ledge_core::switch::Switch;
use ledge_win::{
    Result,
    apps::Icon,
    media::{MediaCommand, MediaPlayer, MediaWatcher},
    picture,
};

use super::Playing;
use crate::worker::{Reporter, Wake, wait};

const SECOND: Duration = Duration::from_secs(1);
/// Players often publish the picture a little after the title.
const COVER_READINGS: u8 = 4;
/// In real pixels, enough for a screen scaled at 200%.
const LARGE_COVER: u32 = 240;
const SMALL_COVER: u32 = 56;

pub enum Request {
    Follow(Switch),
    Command(MediaCommand),
    /// Reports the time that passes, or stops.
    Watch(bool),
    /// Windows announced a change.
    Changed,
}

pub enum Update {
    Playing(Option<Playing>),
    /// The large and the small size.
    Cover(Option<(Icon, Icon)>),
    /// The position moved.
    Tick,
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>, own: Sender<Request>) {
    let mut listener = Listener::new(own);
    loop {
        let first = match wait(requests, listener.period()) {
            Wake::Request(request) => Some(request),
            Wake::Timeout => None,
            Wake::Closed => return,
        };
        // A drag sends many positions, and a new song many changes: they are handled together.
        let mut command = None;
        for request in first.into_iter().chain(requests.try_iter()) {
            match request {
                Request::Follow(switch) => listener.follow(switch),
                Request::Watch(is_watched) => listener.is_watched = is_watched,
                Request::Command(latest) => command = Some(latest),
                Request::Changed => {}
            }
        }
        if let (Some(command), Some(player)) = (command, &listener.player)
            && let Err(error) = player.media.send(command)
        {
            eprintln!("ledge: the player refused the command: {error}");
        }
        if !listener.report(reporter) {
            return;
        }
    }
}

struct Listener {
    own: Sender<Request>,
    player: Option<Player>,
    is_watched: bool,
    /// What the interface knows.
    known: Option<Playing>,
    cover: Vec<u8>,
    cover_readings: u8,
}

struct Player {
    media: MediaPlayer,
    _watcher: MediaWatcher,
}

impl Listener {
    const fn new(own: Sender<Request>) -> Self {
        Self {
            own,
            player: None,
            is_watched: false,
            known: None,
            cover: Vec::new(),
            cover_readings: 0,
        }
    }

    /// `None` when only Windows or the interface can bring news.
    fn period(&self) -> Option<Duration> {
        let is_moving = self.is_watched && self.known.as_ref().is_some_and(Playing::is_running);
        (is_moving || self.cover_readings > 0).then_some(SECOND)
    }

    fn follow(&mut self, switch: Switch) {
        self.player = None;
        if !switch.is_on() {
            return;
        }
        match Player::connect(self.own.clone()) {
            Ok(player) => self.player = Some(player),
            Err(error) => eprintln!("ledge: cannot follow the music: {error}"),
        }
    }

    /// Returns false when nobody listens any more.
    fn report(&mut self, reporter: &Reporter<Update>) -> bool {
        let latest = self.read();
        let is_new_song = match (&latest, &self.known) {
            (Some(latest), Some(known)) => !latest.is_same_song(known),
            (latest, known) => latest.is_some() != known.is_some(),
        };
        let is_predicted = match (&latest, &self.known) {
            (Some(latest), Some(known)) => latest.continues(known),
            (latest, known) => latest.is_none() && known.is_none(),
        };
        if is_new_song {
            self.cover_readings = COVER_READINGS;
        }
        let mut is_heard = true;
        if !is_predicted {
            self.known.clone_from(&latest);
            is_heard = reporter.report(Update::Playing(latest));
        } else if self.is_watched {
            is_heard = reporter.report(Update::Tick);
        }
        if self.cover_readings > 0 {
            self.cover_readings -= 1;
            is_heard &= self.report_cover(reporter);
        }
        is_heard
    }

    /// A player that closes while it is read looks like silence.
    fn read(&self) -> Option<Playing> {
        let media = self.player.as_ref()?.media.now_playing().ok()??;
        Some(Playing::new(&media, Instant::now()))
    }

    fn report_cover(&mut self, reporter: &Reporter<Update>) -> bool {
        let player = self.player.as_ref();
        let encoded = player
            .and_then(|player| player.media.cover().ok().flatten())
            .unwrap_or_default();
        if encoded == self.cover {
            return true;
        }
        self.cover = encoded;
        reporter.report(Update::Cover(decode(&self.cover)))
    }
}

impl Player {
    fn connect(own: Sender<Request>) -> Result<Self> {
        let media = MediaPlayer::connect()?;
        let watcher = media.on_change(move || {
            // Fails only when the thread has ended, and then nobody needs the news.
            let _sent = own.send(Request::Changed);
        })?;
        Ok(Self {
            media,
            _watcher: watcher,
        })
    }
}

/// `None` for a picture that Windows cannot read: the song is shown without it.
fn decode(encoded: &[u8]) -> Option<(Icon, Icon)> {
    let large = picture::decode_square(encoded, LARGE_COVER).ok()?;
    let small = picture::decode_square(encoded, SMALL_COVER).ok()?;
    Some((large, small))
}
