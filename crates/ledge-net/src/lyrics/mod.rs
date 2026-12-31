//! Lyrics from lrclib.net.

mod client;
mod lrc;

use std::time::Duration;

use crate::PlainText;

pub use client::{LRCLIB_URL, LyricsClient};
pub use lrc::parse_lrc;

/// What the lookup sends. These names go to the service as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lyrics {
    Instrumental,
    /// Only the text is known, not its timing.
    Plain(PlainText),
    Synced(SyncedLyrics),
}

/// Lines sorted by time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncedLyrics {
    lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub start: Duration,
    pub text: PlainText,
}

impl SyncedLyrics {
    #[must_use]
    pub fn lines(&self) -> &[LyricLine] {
        &self.lines
    }

    /// The line sung at `position`, `None` before the first one.
    #[must_use]
    pub fn line_at(&self, position: Duration) -> Option<&LyricLine> {
        let next = self.lines.partition_point(|line| line.start <= position);
        self.lines.get(next.checked_sub(1)?)
    }
}
