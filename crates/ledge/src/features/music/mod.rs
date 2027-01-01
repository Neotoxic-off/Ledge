//! What plays on this computer, in any program that tells Windows about it.

mod lyrics;
mod lyrics_pane;
mod playing;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::switch::Switch;
use ledge_win::{
    apps::Icon,
    media::{MediaCommand, Playback},
    shell::Waker,
};

use crate::{
    bar::{LivePill, Percent, Picture},
    features::PanelKind,
    worker::Worker,
};
use lyrics::LyricsFinder;
pub use lyrics::LyricsState;
pub use playing::Playing;
pub use view::MusicView;
use worker::{Request, Update};

const PILL_WIDTH: f32 = 220.0;
const MUSIC_ICON: char = '\u{E8D6}';
/// A paused song stays in the bar this long, to be resumed.
const PAUSE_LIMIT: Duration = Duration::from_mins(5);

/// The picture of the album, in the two sizes that are drawn.
#[derive(Clone)]
pub struct Cover {
    pub large: Rc<Icon>,
    pub small: Rc<Icon>,
}

pub struct Music {
    worker: Worker<Request, Update>,
    lyrics: LyricsFinder,
    state: RefCell<State>,
    switch: Cell<Switch>,
    revision: Cell<u64>,
}

#[derive(Default)]
struct State {
    playing: Option<Playing>,
    cover: Option<Cover>,
    last_heard: Option<Instant>,
}

impl Music {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start_linked("music", waker, worker::run),
            lyrics: LyricsFinder::start(waker),
            state: RefCell::default(),
            switch: Cell::new(Switch::Off),
            revision: Cell::new(0),
        }
    }

    /// Applies the setting, when it changed.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch {
            self.worker.request(Request::Follow(switch));
        }
    }

    /// Takes the reports of the worker.
    pub fn poll(&self) {
        let mut has_news = self.lyrics.poll();
        for update in self.worker.updates() {
            has_news = true;
            self.state.borrow_mut().take(update);
        }
        if has_news {
            self.revision.set(self.revision.get() + 1);
        }
    }

    /// Changes each time there is something new to show.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    pub fn playing(&self) -> Option<Playing> {
        self.state.borrow().playing.clone()
    }

    pub fn cover(&self) -> Option<Cover> {
        self.state.borrow().cover.clone()
    }

    pub fn send(&self, command: MediaCommand) {
        self.worker.request(Request::Command(command));
    }

    /// Moves in the song; `part` goes from 0 to 1. The new position shows at once.
    pub fn seek(&self, part: f32) {
        let mut state = self.state.borrow_mut();
        if let Some(playing) = &mut state.playing {
            let position = playing.duration.mul_f32(part.clamp(0.0, 1.0));
            playing.position = position;
            playing.read_at = Instant::now();
            self.worker
                .request(Request::Command(MediaCommand::Seek(position)));
        }
    }

    /// While the panel is open, the position is reported every second.
    fn set_watched(&self, is_watched: bool) {
        self.worker.request(Request::Watch(is_watched));
    }

    /// Sends the title of the song to the lyrics service, once per song.
    fn look_for_lyrics(&self) {
        if let Some(playing) = &self.state.borrow().playing {
            self.lyrics.find(playing);
        }
    }

    fn forget_lyrics(&self) {
        self.lyrics.forget();
    }

    fn lyrics(&self) -> LyricsState {
        self.lyrics.state()
    }

    pub fn pill(&self) -> Option<LivePill> {
        let state = self.state.borrow();
        let playing = state.playing.as_ref()?;
        if !state.is_current() {
            return None;
        }
        let cover = state.cover.as_ref();
        Some(LivePill {
            panel: PanelKind::Music,
            subject: "Music",
            picture: cover.map_or(Picture::Glyph(MUSIC_ICON), |cover| {
                Picture::Cover(Rc::clone(&cover.small))
            }),
            title: playing.title.clone(),
            progress: playing.part_at(Instant::now()).map(Percent::of),
            width: PILL_WIDTH,
        })
    }
}

impl State {
    fn take(&mut self, update: Update) {
        match update {
            Update::Playing(latest) => {
                if self.is_playing() || latest.as_ref().is_some_and(Playing::is_running) {
                    self.last_heard = Some(Instant::now());
                }
                self.playing = latest;
            }
            Update::Cover(icons) => {
                self.cover = icons.map(|(large, small)| Cover {
                    large: Rc::new(large),
                    small: Rc::new(small),
                });
            }
            Update::Tick => {}
        }
    }

    fn is_playing(&self) -> bool {
        self.playing.as_ref().is_some_and(Playing::is_running)
    }

    /// True while the song plays, and for a while after a pause.
    fn is_current(&self) -> bool {
        let is_recent = self
            .last_heard
            .is_some_and(|heard| heard.elapsed() < PAUSE_LIMIT);
        self.is_playing() || is_recent
    }
}

/// The command of the button in the middle.
pub const fn toggle(playback: Playback) -> (&'static str, char) {
    match playback {
        Playback::Playing => ("Pause", '\u{E769}'),
        Playback::Paused => ("Play", '\u{E768}'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(playback: Playback) -> Playing {
        Playing {
            title: "Song".to_owned(),
            artist: String::new(),
            album: String::new(),
            playback,
            position: Duration::ZERO,
            duration: Duration::from_secs(100),
            read_at: Instant::now(),
        }
    }

    #[test]
    fn a_song_that_never_played_stays_out_of_the_bar() {
        let mut state = State::default();
        state.take(Update::Playing(Some(song(Playback::Paused))));
        assert!(!state.is_current());
    }

    #[test]
    fn a_song_just_paused_stays_in_the_bar() {
        let mut state = State::default();
        state.take(Update::Playing(Some(song(Playback::Playing))));
        assert!(state.is_current());
        state.take(Update::Playing(Some(song(Playback::Paused))));
        assert!(state.is_current());
    }
}
