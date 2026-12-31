//! A song and where it is.

use std::time::{Duration, Instant};

use ledge_core::text::{CharLimit, sanitize};
use ledge_win::media::{NowPlaying, Playback};

const MAX_TEXT: CharLimit = CharLimit(200);
/// Players report their position with some delay: less than this is not a jump.
const DRIFT: Duration = Duration::from_millis(1500);

/// The texts come from other programs and are cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playback: Playback,
    /// Where the song was at `read_at`.
    pub position: Duration,
    /// Zero when the player does not tell, for example for a radio.
    pub duration: Duration,
    pub read_at: Instant,
}

impl Playing {
    pub fn new(media: &NowPlaying, read_at: Instant) -> Self {
        let title = sanitize(&media.title, MAX_TEXT);
        Self {
            title: if title.is_empty() {
                "Unknown title".to_owned()
            } else {
                title
            },
            artist: sanitize(&media.artist, MAX_TEXT),
            album: sanitize(&media.album, MAX_TEXT),
            playback: media.playback,
            position: media.position,
            duration: media.duration,
            read_at,
        }
    }

    pub fn is_running(&self) -> bool {
        self.playback == Playback::Playing
    }

    pub fn position_at(&self, now: Instant) -> Duration {
        let elapsed = match self.playback {
            Playback::Playing => now.saturating_duration_since(self.read_at),
            Playback::Paused => Duration::ZERO,
        };
        let position = self.position + elapsed;
        if self.duration.is_zero() {
            position
        } else {
            position.min(self.duration)
        }
    }

    /// From 0 to 1, or `None` for a song without a known end.
    pub fn part_at(&self, now: Instant) -> Option<f64> {
        let duration = self.duration.as_secs_f64();
        (duration > 0.0).then(|| self.position_at(now).as_secs_f64() / duration)
    }

    pub fn is_same_song(&self, other: &Self) -> bool {
        (&self.title, &self.artist, &self.album) == (&other.title, &other.artist, &other.album)
    }

    /// True when `earlier` already predicts this reading, so that nothing has to be drawn.
    pub fn continues(&self, earlier: &Self) -> bool {
        let predicted = earlier.position_at(self.read_at);
        self.is_same_song(earlier)
            && self.playback == earlier.playback
            && self.duration == earlier.duration
            && self.position.abs_diff(predicted) < DRIFT
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::apps::AppId;

    use super::*;

    fn read(position: u64, playback: Playback, read_at: Instant) -> Playing {
        let media = NowPlaying {
            app: AppId("player".to_owned()),
            title: "Title\u{202e}\n".to_owned(),
            artist: "Artist".to_owned(),
            album: String::new(),
            playback,
            position: Duration::from_secs(position),
            duration: Duration::from_secs(200),
        };
        Playing::new(&media, read_at)
    }

    #[test]
    fn position_moves_only_while_playing_and_stops_at_the_end() {
        let start = Instant::now();
        let later = start + Duration::from_secs(50);
        assert_eq!(read(10, Playback::Playing, start).part_at(later), Some(0.3));
        assert_eq!(read(10, Playback::Paused, start).part_at(later), Some(0.05));
        assert_eq!(
            read(190, Playback::Playing, start).part_at(later),
            Some(1.0)
        );
    }

    #[test]
    fn a_reading_continues_the_one_that_predicted_it() {
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let first = read(10, Playback::Playing, start);
        assert!(read(15, Playback::Playing, later).continues(&first));
        assert!(read(16, Playback::Playing, later).continues(&first));
        assert!(!read(40, Playback::Playing, later).continues(&first));
        assert!(!read(15, Playback::Paused, later).continues(&first));
    }

    #[test]
    fn titles_are_cleaned() {
        assert_eq!(read(0, Playback::Paused, Instant::now()).title, "Title");
    }
}
