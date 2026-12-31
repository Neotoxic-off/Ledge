//! Finds the lyrics of the current song. Nothing is sent before the user turns them on.

use std::{cell::RefCell, rc::Rc, sync::mpsc::Receiver};

use ledge_net::{
    Result, SecureUrl,
    lyrics::{LRCLIB_URL, Lyrics, LyricsClient, Track},
};
use ledge_win::shell::Waker;

use super::Playing;
use crate::worker::{Reporter, Wake, Worker, wait};

/// What the panel shows of the lyrics.
#[derive(Clone)]
pub enum LyricsState {
    Searching,
    Missing,
    Failed,
    Found(Rc<Lyrics>),
}

/// The title and the artist: other details may arrive later for the same song.
type SongKey = (String, String);

/// The answer for a song.
struct Answer {
    song: SongKey,
    lyrics: Result<Option<Lyrics>>,
}

pub struct LyricsFinder {
    worker: Worker<Track, Answer>,
    wanted: RefCell<Option<SongKey>>,
    state: RefCell<LyricsState>,
}

impl LyricsFinder {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("lyrics", waker, run),
            wanted: RefCell::default(),
            state: RefCell::new(LyricsState::Searching),
        }
    }

    pub fn state(&self) -> LyricsState {
        self.state.borrow().clone()
    }

    pub fn find(&self, playing: &Playing) {
        let song = (playing.title.clone(), playing.artist.clone());
        if self.wanted.borrow().as_ref() == Some(&song) {
            return;
        }
        let track = Track {
            artist: playing.artist.clone(),
            title: playing.title.clone(),
            album: Some(playing.album.clone()).filter(|album| !album.is_empty()),
            duration: Some(playing.duration).filter(|duration| !duration.is_zero()),
        };
        self.wanted.replace(Some(song));
        self.state.replace(if self.worker.send(track) {
            LyricsState::Searching
        } else {
            LyricsState::Failed
        });
    }

    pub fn forget(&self) {
        self.wanted.take();
    }

    /// Takes the answers; an answer for an earlier song is dropped. Returns true for news.
    pub fn poll(&self) -> bool {
        let mut has_news = false;
        for answer in self.worker.updates() {
            if self.wanted.borrow().as_ref() == Some(&answer.song) {
                self.state.replace(state_of(answer.lyrics));
                has_news = true;
            }
        }
        has_news
    }
}

fn state_of(lyrics: Result<Option<Lyrics>>) -> LyricsState {
    match lyrics {
        Ok(Some(lyrics)) => LyricsState::Found(Rc::new(lyrics)),
        Ok(None) => LyricsState::Missing,
        Err(error) => {
            eprintln!("ledge: cannot read the lyrics: {error}");
            LyricsState::Failed
        }
    }
}

fn run(requests: &Receiver<Track>, reporter: &Reporter<Answer>) {
    let service = SecureUrl::parse(LRCLIB_URL).map(LyricsClient::new);
    let Ok(client) = service else {
        return;
    };
    while let Wake::Request(first) = wait(requests, None) {
        // Skipping songs quickly must not look all of them up.
        let track = requests.try_iter().last().unwrap_or(first);
        let answer = Answer {
            lyrics: client.find(&track),
            song: (track.title, track.artist),
        };
        if !reporter.report(answer) {
            return;
        }
    }
}
