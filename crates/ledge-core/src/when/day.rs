//! Dates: `tomorrow`, `next friday`, `14 january`, `the 1st`, `2027-01-14`, `in 3 weeks`.

use jiff::civil::{Date, DateTime, Time};
use jiff::{Span, ToSpan};

use super::WhenError;
use super::clock::find_times;
use super::duration::find_duration;
use super::found::{Day, Found, Search};
use super::names::{Form, count, month, weekday};
use super::words::Words;
use crate::schedule::{add_days, monday_of};

const TONIGHT: Time = Time::constant(20, 0, 0, 0);
const DAYS_IN_WEEK: i32 = 7;
const YEAR_DIGITS: usize = 4;
/// It has a 29 February, which is a valid date some years.
const LEAP_YEAR: i16 = 2024;

pub(super) fn find_day(words: Words, after_connector: bool, now: DateTime) -> Search {
    if let Some(found) = find_relative_day(words, now) {
        return Ok(Some(found));
    }
    if let Some((day, form)) = weekday(words.at(0)) {
        let is_date = form == Form::Full
            || after_connector
            || words.len() == 1
            || matches!(words.at(1), "at" | "from")
            || find_times(words.skip(1))?.is_some();
        return Ok(is_date.then(|| Found::day(1, Day::Weekday(day))));
    }
    if let Some(date) = numeric_date(words.at(0))? {
        return Ok(Some(Found::day(1, Day::On(date))));
    }
    find_month_day(words, after_connector)
}

fn find_relative_day(words: Words, now: DateTime) -> Option<Found> {
    let today = now.date();
    let in_days = |used, days| Some(Found::day(used, Day::On(add_days(today, days)?)));
    let later = |span: Span| Some(Found::day(2, Day::On(today.checked_add(span).ok()?)));
    match (words.at(0), words.at(1), words.at(2)) {
        ("today", _, _) => in_days(1, 0),
        ("tonight", _, _) => Some(Found {
            usual_time: Some(TONIGHT),
            ..Found::day(1, Day::On(today))
        }),
        ("tomorrow", _, _) => in_days(1, 1),
        ("day", "after", "tomorrow") => in_days(3, 2),
        ("in", _, _) => find_delay(words.skip(1), now),
        ("next", "week", _) => in_days(2, DAYS_IN_WEEK),
        ("next", "month", _) => later(1.month()),
        ("next", "year", _) => later(1.year()),
        ("next", name, _) => in_next_week(name, today),
        ("this", name, _) => weekday(name).map(|(day, _)| Found::day(2, Day::Weekday(day))),
        _ => None,
    }
}

/// `next friday` is the friday of the week after this one.
fn in_next_week(name: &str, today: Date) -> Option<Found> {
    let (day, _) = weekday(name)?;
    let offset = DAYS_IN_WEEK + i32::from(day.to_monday_zero_offset());
    Some(Found::day(2, Day::On(add_days(monday_of(today)?, offset)?)))
}

/// What follows `in`: `20 minutes`, `an hour`, `3 weeks`.
fn find_delay(words: Words, now: DateTime) -> Option<Found> {
    if let Some((used, delay)) = find_duration(words) {
        let at = now.checked_add(delay).ok()?;
        let whole_seconds = at.time().with().subsec_nanosecond(0).build().ok()?;
        return Some(Found {
            time: Some(whole_seconds),
            ..Found::day(used + 1, Day::On(at.date()))
        });
    }
    let unit = match words.at(1) {
        "day" | "days" => 1.day(),
        "week" | "weeks" => 1.week(),
        "month" | "months" => 1.month(),
        "year" | "years" => 1.year(),
        _ => return None,
    };
    let amount = i64::try_from(count(words.at(0))?).ok()?;
    let span = unit.checked_mul(amount).ok()?;
    Some(Found::day(3, Day::On(now.date().checked_add(span).ok()?)))
}

/// `2027-01-14` or `14/01/2027`.
fn numeric_date(word: &str) -> Result<Option<Date>, WhenError> {
    let separator = if word.contains('/') { '/' } else { '-' };
    let parts: Vec<&str> = word.split(separator).collect();
    let (year, month, day) = match (separator, parts.as_slice()) {
        ('-', [year, month, day]) | ('/', [day, month, year]) => (*year, *month, *day),
        _ => return Ok(None),
    };
    let is_number = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let is_short = |part: &str| (1..=2).contains(&part.len()) && is_number(part);
    if year.len() != YEAR_DIGITS || !is_number(year) || !is_short(month) || !is_short(day) {
        return Ok(None);
    }
    let date = match (year.parse(), month.parse(), day.parse()) {
        (Ok(year), Ok(month), Ok(day)) => Date::new(year, month, day).ok(),
        _ => None,
    };
    date.map(Some)
        .ok_or_else(|| WhenError::InvalidDate(word.to_owned()))
}

/// `14 january 2027`, `jan 14th`, `the 14th of january`, `the 1st`.
fn find_month_day(words: Words, after_connector: bool) -> Search {
    let article = usize::from(words.at(0) == "the");
    let rest = words.skip(article);
    if let Some((used, month, day)) = month_and_day(rest) {
        return dated(rest, used, month, day).map(|found| Some(found.after(article)));
    }
    let is_announced = article > 0 || after_connector;
    Ok(match day_number(rest.at(0)) {
        Some((day, Numeral::Ordinal)) if is_announced => {
            Some(Found::day(article + 1, Day::OfMonth(day)))
        }
        _ => None,
    })
}

/// How many words were used, the month and the day.
fn month_and_day(words: Words) -> Option<(usize, i8, i8)> {
    if let Some(month) = month(words.at(0)) {
        let (day, _) = day_number(words.at(1))?;
        return Some((2, month, day));
    }
    let (day, _) = day_number(words.at(0))?;
    let preposition = usize::from(words.at(1) == "of");
    let month = month(words.at(1 + preposition))?;
    Some((2 + preposition, month, day))
}

/// Checks a month and a day, with the year that may follow them.
fn dated(words: Words, used: usize, month: i8, day: i8) -> Result<Found, WhenError> {
    let invalid = |count| WhenError::InvalidDate(words.first(count));
    match year(words.at(used)) {
        Some(year) => Date::new(year, month, day)
            .map(|date| Found::day(used + 1, Day::On(date)))
            .map_err(|_| invalid(used + 1)),
        None => Date::new(LEAP_YEAR, month, day)
            .map(|_| Found::day(used, Day::OfYear { month, day }))
            .map_err(|_| invalid(used)),
    }
}

fn year(word: &str) -> Option<i16> {
    let year = word.parse().ok()?;
    (word.len() == YEAR_DIGITS && (2000..2200).contains(&year)).then_some(year)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Numeral {
    Cardinal,
    Ordinal,
}

/// `14` or `14th`.
fn day_number(word: &str) -> Option<(i8, Numeral)> {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let numeral = match &word[digits.len()..] {
        "" => Numeral::Cardinal,
        "st" | "nd" | "rd" | "th" => Numeral::Ordinal,
        _ => return None,
    };
    let is_number = digits.len() <= 2 && digits.bytes().all(|b| b.is_ascii_digit());
    let day = digits.parse().ok().filter(|day| (1..=31).contains(day))?;
    is_number.then_some((day, numeral))
}
