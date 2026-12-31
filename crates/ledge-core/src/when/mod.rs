//! Natural entry: `Dentist tomorrow 15:00` gives a title, a date, a time and a recurrence.
//! `15:00-16:30`, `15:00 to 16:30` and `15:00 for 2 hours` also give an end.

mod clock;
mod day;
mod duration;
mod found;
mod names;
mod repeat;
mod resolve;
#[cfg(test)]
mod tests;
mod words;

use jiff::civil::DateTime;
use thiserror::Error;

pub use duration::parse_duration;

use crate::schedule::Schedule;
use crate::text::{CharLimit, sanitize};
use clock::{find_bare_hour, find_times};
use day::find_day;
use found::{Found, Search};
use repeat::find_repeat;
use resolve::resolve;
use words::{Words, plain_words};

/// Longest accepted text, in characters.
pub const MAX_LENGTH: usize = 300;
const MAX_TITLE: CharLimit = CharLimit(200);

/// Why a text gives no entry. The message can be shown as it is.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WhenError {
    #[error("Type something like “Dentist tomorrow 15:00”")]
    Empty,
    #[error("This text is too long")]
    TooLong,
    #[error("Add a date or a time, like “tomorrow 15:00”")]
    NoDate,
    #[error("“{0}” is not a valid date")]
    InvalidDate(String),
    #[error("“{0}” is not a valid time")]
    InvalidTime(String),
}

/// What the first words ask for: `alarm 7:30`, `remind me to…`, or anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Event,
    Reminder,
    Alarm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Empty for an entry such as `in 20 minutes`.
    pub title: String,
    pub kind: EntryKind,
    pub schedule: Schedule,
}

/// Understands `text` relative to `now`, the local time. Dates written with slashes are day first.
///
/// # Errors
/// A [`WhenError`] that says what is missing or wrong.
pub fn parse(text: &str, now: DateTime) -> Result<Entry, WhenError> {
    if text.chars().count() > MAX_LENGTH {
        return Err(WhenError::TooLong);
    }
    let originals: Vec<&str> = text.split_whitespace().collect();
    let plain = plain_words(&originals);
    let words = Words::new(&plain);
    if words.is_empty() {
        return Err(WhenError::Empty);
    }
    let (kind, mut index) = entry_kind(words);
    let mut title: Vec<&str> = Vec::new();
    let mut known = Found::default();
    while index < originals.len() {
        if let Some(found) = find(words.skip(index), &known, kind, now)? {
            index += found.words;
            known.complete_with(&found);
        } else {
            title.push(originals[index]);
            index += 1;
        }
    }
    Ok(Entry {
        title: tidy_title(&title),
        kind,
        schedule: resolve(&known, now).ok_or(WhenError::NoDate)?,
    })
}

/// The kind, and how many words said it.
fn entry_kind(words: Words) -> (EntryKind, usize) {
    match (words.at(0), words.at(1), words.at(2)) {
        ("alarm", _, _) => (EntryKind::Alarm, 1),
        ("remind", "me", "to") => (EntryKind::Reminder, 3),
        ("remind", "me", _) | ("reminder", "to", _) => (EntryKind::Reminder, 2),
        ("reminder", _, _) => (EntryKind::Reminder, 1),
        _ => (EntryKind::Event, 0),
    }
}

fn tidy_title(words: &[&str]) -> String {
    sanitize(&words.join(" "), MAX_TITLE)
        .trim_matches([',', ';', ':', '-', ' '])
        .to_owned()
}

/// Looks for a recurrence, a date or a time at the start of `words`, skipping what is already known.
fn find(words: Words, known: &Found, kind: EntryKind, now: DateTime) -> Search {
    let connector = words.at(0);
    let is_connector = matches!(connector, "on" | "at" | "by" | "from" | "starting" | "@");
    let skipped = usize::from(is_connector);
    let rest = words.skip(skipped);
    let mut found = None;
    if known.repeat.is_none() {
        found = find_repeat(rest, known, now)?;
    }
    if found.is_none() && known.day.is_none() {
        found = find_day(rest, is_connector, now)?;
    }
    if found.is_none() && known.time.is_none() {
        let announces_hour = matches!(connector, "at" | "@") || kind == EntryKind::Alarm;
        found = match find_times(rest)? {
            None if announces_hour => find_bare_hour(rest, now)?,
            time => time,
        };
    }
    Ok(found.map(|found| found.after(skipped)))
}
