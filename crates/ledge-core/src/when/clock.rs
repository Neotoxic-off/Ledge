//! Times: `15:00`, `3pm`, `3:30 pm`, `15h30`, `noon`, and how long they last.

use std::time::Duration;

use jiff::civil::{DateTime, Time};

use super::WhenError;
use super::day::find_day;
use super::duration::find_duration;
use super::found::{Found, Search};
use super::repeat::find_repeat;
use super::words::Words;

const NOON: Time = Time::constant(12, 0, 0, 0);
const HALF_DAY: i8 = 12;
const MAX_HOUR_DIGITS: usize = 2;
const MINUTE_DIGITS: usize = 2;
const DASHES: [char; 2] = ['-', '\u{2013}'];
const DAY: Duration = Duration::from_hours(24);

#[derive(Clone, Copy)]
enum Half {
    Morning,
    Afternoon,
}

/// The two numbers of a time as they were typed.
struct Clock<'a> {
    hour: &'a str,
    minute: &'a str,
}

/// A time, and its end when it is said.
pub(super) fn find_times(words: Words) -> Search {
    if let Some((left, right)) = words.at(0).split_once(DASHES) {
        let both = [left.to_owned(), right.to_owned()];
        let both = Words::new(&both);
        // `10-12` and `well-known` are no times.
        return Ok(match (find_time(both)?, find_time(both.skip(1))?) {
            (
                Some(start),
                Some(Found {
                    time: Some(end), ..
                }),
            ) => Some(start.until(0, end)),
            _ => None,
        });
    }
    let Some(start) = find_time(words)? else {
        return Ok(None);
    };
    let end = find_end(words.skip(start.words), start.time)?;
    Ok(Some(match end {
        Some((used, end)) => start.until(used, end),
        None => start,
    }))
}

/// `to 16:30` or `for 2 hours`, and how many words that takes.
fn find_end(words: Words, start: Option<Time>) -> Result<Option<(usize, Time)>, WhenError> {
    let rest = words.skip(1);
    match words.at(0) {
        "-" | "\u{2013}" | "to" | "until" | "till" => {
            let end = find_time(rest)?;
            Ok(end.and_then(|found| Some((found.words + 1, found.time?))))
        }
        "for" => Ok(find_duration(rest)
            .filter(|(_, duration)| *duration < DAY)
            .and_then(|(used, duration)| Some((used + 1, start?.wrapping_add(duration))))),
        _ => Ok(None),
    }
}

fn find_time(words: Words) -> Search {
    let first = words.at(0);
    match first {
        "noon" => return Ok(Some(Found::time(1, NOON))),
        "midnight" => return Ok(Some(Found::time(1, Time::midnight()))),
        _ => {}
    }
    let (digits, half, used) = match (split_half(first), split_half(words.at(1))) {
        ((digits, Some(half)), _) => (digits, Some(half), 1),
        ((digits, None), ("", Some(half))) => (digits, Some(half), 2),
        ((digits, None), _) => (digits, None, 1),
    };
    let Some(clock) = split_clock(digits, half) else {
        return Ok(None);
    };
    match clock.time(half) {
        Some(time) => Ok(Some(Found::time(used, time))),
        // `25:00` can only be a mistake; `99 pm` can be a title.
        None if first.contains(':') => Err(WhenError::InvalidTime(first.to_owned())),
        None => Ok(None),
    }
}

fn split_clock(digits: &str, half: Option<Half>) -> Option<Clock<'_>> {
    let (hour, minute) = match digits.split_once([':', 'h']) {
        Some((hour, "")) if digits.ends_with('h') => (hour, "00"),
        Some(parts) => parts,
        None if half.is_some() => (digits, "00"),
        None => return None,
    };
    let is_number = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let is_clock = (1..=MAX_HOUR_DIGITS).contains(&hour.len())
        && minute.len() == MINUTE_DIGITS
        && is_number(hour)
        && is_number(minute);
    is_clock.then_some(Clock { hour, minute })
}

impl Clock<'_> {
    fn time(&self, half: Option<Half>) -> Option<Time> {
        let hour = to_24_hours(self.hour.parse().ok()?, half)?;
        Time::new(hour, self.minute.parse().ok()?, 0, 0).ok()
    }
}

fn split_half(word: &str) -> (&str, Option<Half>) {
    let suffixes = [
        ("am", Half::Morning),
        ("a.m", Half::Morning),
        ("pm", Half::Afternoon),
        ("p.m", Half::Afternoon),
    ];
    suffixes
        .into_iter()
        .find_map(|(suffix, half)| Some((word.strip_suffix(suffix)?, Some(half))))
        .unwrap_or((word, None))
}

fn to_24_hours(hour: i8, half: Option<Half>) -> Option<i8> {
    match half {
        None => Some(hour),
        Some(_) if !(1..=HALF_DAY).contains(&hour) => None,
        Some(Half::Morning) => Some(hour % HALF_DAY),
        Some(Half::Afternoon) => Some(hour % HALF_DAY + HALF_DAY),
    }
}

/// `at 9`, only when nothing or another date follows: `at 5 Main Street` is an address.
pub(super) fn find_bare_hour(words: Words, now: DateTime) -> Search {
    let hour = words.at(0);
    if hour.len() > MAX_HOUR_DIGITS {
        return Ok(None);
    }
    let Some(time) = hour
        .parse()
        .ok()
        .and_then(|hour| Time::new(hour, 0, 0, 0).ok())
    else {
        return Ok(None);
    };
    let rest = words.skip(1);
    let has_connector = rest.at(0) == "on";
    let date = rest.skip(usize::from(has_connector));
    let is_time = rest.is_empty()
        || find_day(date, has_connector, now)?.is_some()
        || find_repeat(rest, &Found::default(), now)?.is_some();
    Ok(is_time.then(|| Found::time(1, time)))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::when::parse;

    fn read(text: &str) -> Result<(String, Option<Time>, Option<Time>), WhenError> {
        let entry = parse(text, date(2027, 1, 4).at(8, 0, 0, 0))?;
        Ok((entry.title, entry.schedule.time, entry.schedule.end))
    }

    #[test]
    fn an_end_is_read_after_the_time() {
        let from = Some(Time::constant(15, 0, 0, 0));
        let until = Some(Time::constant(16, 30, 0, 0));
        for text in [
            "Dentist 15:00-16:30",
            "Dentist 15:00 - 16:30",
            "Dentist from 3pm to 4:30 pm",
            "Dentist tomorrow 15:00 until 16:30",
            "Dentist at 15:00 for 1h30",
            "Dentist Friday 15:00-16:30",
        ] {
            let expected = ("Dentist".to_owned(), from, until);
            assert_eq!(read(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn what_is_no_end_stays_in_the_title() {
        let nine = Some(Time::constant(9, 0, 0, 0));
        for (text, title) in [
            ("9:00 to the well-known shop", "to the well-known shop"),
            ("9:00 for 3 friends", "for 3 friends"),
            ("Rooms 10-12 at 9:00", "Rooms 10-12"),
        ] {
            assert_eq!(read(text), Ok((title.to_owned(), nine, None)), "{text}");
        }
        assert_eq!(read("Trip 9:00 to 9:00").map(|read| read.2), Ok(None));
        assert_eq!(
            read("Trip 9:00 to 25:00"),
            Err(WhenError::InvalidTime("25:00".to_owned()))
        );
    }

    #[test]
    fn an_end_can_be_on_the_next_day() -> Result<(), WhenError> {
        let evening = date(2027, 1, 4).at(22, 0, 0, 0);
        let schedule = parse("Party 22:00 for 4 hours", date(2027, 1, 4).at(8, 0, 0, 0))?.schedule;
        let end = date(2027, 1, 5).at(2, 0, 0, 0);
        assert_eq!(schedule.end_after(evening), Some(end));
        Ok(())
    }
}
