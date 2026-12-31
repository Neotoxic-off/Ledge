//! What a few words mean.

use jiff::civil::{Date, Time, Weekday};

use super::WhenError;
use crate::schedule::Repeat;

/// A date as it was typed, before it is compared to today.
#[derive(Debug, Clone, Copy)]
pub(super) enum Day {
    On(Date),
    Weekday(Weekday),
    OfMonth(i8),
    OfYear { month: i8, day: i8 },
}

/// The meaning of `words` words, or of the whole text once completed.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) words: usize,
    pub(super) day: Option<Day>,
    pub(super) time: Option<Time>,
    /// Only known with a time.
    pub(super) end: Option<Time>,
    /// Used when no time is given: `tonight` means 20:00.
    pub(super) usual_time: Option<Time>,
    pub(super) repeat: Option<Repeat>,
}

pub(super) type Search = Result<Option<Found>, WhenError>;

impl Found {
    pub(super) fn day(words: usize, day: Day) -> Self {
        Self {
            words,
            day: Some(day),
            ..Self::default()
        }
    }

    pub(super) fn time(words: usize, time: Time) -> Self {
        Self {
            words,
            time: Some(time),
            ..Self::default()
        }
    }

    /// The same time, which now ends after `words` more words.
    pub(super) const fn until(mut self, words: usize, end: Time) -> Self {
        self.words += words;
        self.end = Some(end);
        self
    }

    pub(super) fn repeat(words: usize, repeat: Repeat) -> Self {
        Self {
            words,
            repeat: Some(repeat),
            ..Self::default()
        }
    }

    /// The same meaning, with `skipped` words before it.
    pub(super) const fn after(mut self, skipped: usize) -> Self {
        self.words += skipped;
        self
    }

    /// Adds what is not known yet.
    pub(super) fn complete_with(&mut self, other: &Self) {
        self.day = self.day.or(other.day);
        if self.time.is_none() {
            self.time = other.time;
            self.end = other.end;
        }
        self.usual_time = self.usual_time.or(other.usual_time);
        self.repeat = self.repeat.or(other.repeat);
    }
}
