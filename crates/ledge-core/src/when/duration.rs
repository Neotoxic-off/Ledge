//! Durations: `20 minutes`, `1h30`, `half an hour`.

use std::time::Duration;

use super::MAX_LENGTH;
use super::names::count;
use super::words::{Words, plain_words};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const MAX_SECONDS: u64 = 366 * 24 * HOUR;

/// Reads a duration for the timer: `20 minutes`, `1h30`, `90s`, `half an hour`, or `5` for five minutes.
#[must_use]
pub fn parse_duration(text: &str) -> Option<Duration> {
    if text.len() > MAX_LENGTH {
        return None;
    }
    let originals: Vec<&str> = text.split_whitespace().collect();
    let plain = plain_words(&originals);
    if let [word] = plain.as_slice()
        && let Ok(minutes) = word.parse::<u64>()
    {
        return seconds(minutes, MINUTE).map(Duration::from_secs);
    }
    let (used, found) = find_duration(Words::new(&plain))?;
    (used == plain.len()).then_some(found)
}

/// The duration at the start of `words`, and how many words it takes.
pub(super) fn find_duration(words: Words) -> Option<(usize, Duration)> {
    let mut used = 0;
    let mut total = 0;
    loop {
        let skipped = usize::from(used > 0 && words.at(used) == "and");
        let Some((part_words, part)) = find_part(words.skip(used + skipped)) else {
            break;
        };
        used += skipped + part_words;
        total = seconds(total + part, 1)?;
    }
    (total > 0).then_some((used, Duration::from_secs(total)))
}

/// One amount: `half an hour`, `20 minutes` or `20min`.
fn find_part(words: Words) -> Option<(usize, u64)> {
    if (words.at(0), words.at(1), words.at(2)) == ("half", "an", "hour") {
        return Some((3, HOUR / 2));
    }
    if let (Some(amount), Some(unit)) = (count(words.at(0)), unit_seconds(words.at(1))) {
        return Some((2, seconds(amount, unit)?));
    }
    compact(words.at(0)).map(|part| (1, part))
}

/// `20min`, `1h30`, `1h30m10s`.
fn compact(word: &str) -> Option<u64> {
    let mut rest = word;
    let mut total = 0;
    let mut previous_unit = 0;
    while !rest.is_empty() {
        let (digits, after) = split_after(rest, |c| c.is_ascii_digit());
        let (letters, next) = split_after(after, |c| !c.is_ascii_digit());
        let unit = if letters.is_empty() && previous_unit == HOUR {
            MINUTE
        } else {
            unit_seconds(letters)?
        };
        total = seconds(total + seconds(digits.parse().ok()?, unit)?, 1)?;
        previous_unit = unit;
        rest = next;
    }
    (total > 0).then_some(total)
}

fn split_after(text: &str, accepted: impl Fn(char) -> bool) -> (&str, &str) {
    text.split_at(text.find(|c| !accepted(c)).unwrap_or(text.len()))
}

fn unit_seconds(unit: &str) -> Option<u64> {
    match unit {
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(HOUR),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(MINUTE),
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1),
        _ => None,
    }
}

/// `None` above a year, which also keeps every sum in range.
fn seconds(count: u64, unit: u64) -> Option<u64> {
    count
        .checked_mul(unit)
        .filter(|seconds| *seconds <= MAX_SECONDS)
}
