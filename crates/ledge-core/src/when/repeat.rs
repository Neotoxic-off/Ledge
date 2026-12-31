//! Recurrences: `daily`, `mondays`, `every 2 weeks`, `every mon, wed and fri`, `every 14 january`.

use jiff::civil::DateTime;

use super::day::find_day;
use super::found::{Day, Found, Search};
use super::names::{Form, weekday};
use super::words::Words;
use crate::schedule::{Interval, Repeat, Weekdays};

/// Replaced by the day of the first date, once it is known.
const UNKNOWN_DAY: i8 = 0;

pub(super) fn find_repeat(words: Words, known: &Found, now: DateTime) -> Search {
    let first = words.at(0);
    if let Some(repeat) = single_word(first) {
        return Ok(Some(Found::repeat(1, repeat)));
    }
    if !matches!(first, "every" | "each") {
        return Ok(None);
    }
    let rest = words.skip(1);
    if let Some(found) = every_period(rest).or_else(|| every_weekday(rest)) {
        return Ok(Some(found.after(1)));
    }
    if known.day.is_some() {
        return Ok(None);
    }
    Ok(every_date(rest, now)?.map(|found| found.after(1)))
}

const fn every_week_on(days: Weekdays) -> Repeat {
    Repeat::Weekly {
        every: Interval::ONE,
        days,
    }
}

/// `day`, `month`… alone or with an interval.
fn period(name: &str, every: Interval) -> Option<Repeat> {
    Some(match name {
        "day" | "days" => Repeat::Daily { every },
        "week" | "weeks" => Repeat::Weekly {
            every,
            days: Weekdays::new(),
        },
        "month" | "months" => Repeat::Monthly {
            every,
            day: UNKNOWN_DAY,
        },
        "year" | "years" => Repeat::Yearly { every },
        "weekday" | "weekdays" => every_week_on(Weekdays::WORKDAYS),
        "weekend" | "weekends" => every_week_on(Weekdays::WEEKEND),
        _ => return None,
    })
}

fn single_word(word: &str) -> Option<Repeat> {
    match word {
        "daily" => period("day", Interval::ONE),
        "weekly" => period("week", Interval::ONE),
        "monthly" => period("month", Interval::ONE),
        "yearly" | "annually" => period("year", Interval::ONE),
        "weekdays" | "weekends" => period(word, Interval::ONE),
        _ => match weekday(word.strip_suffix('s')?)? {
            (day, Form::Full) => Some(every_week_on(Weekdays::new().with(day))),
            (_, Form::Short) => None,
        },
    }
}

/// The interval at the start of `words`, and how many words it takes.
fn interval(words: Words) -> (usize, Interval) {
    let count = match words.at(0) {
        "other" | "second" => Some(2),
        number => number.parse().ok(),
    };
    count
        .and_then(Interval::new)
        .map_or((0, Interval::ONE), |every| (1, every))
}

fn every_period(words: Words) -> Option<Found> {
    let (used, every) = interval(words);
    period(words.at(used), every).map(|repeat| Found::repeat(used + 1, repeat))
}

/// `monday`, or `mon, wed and fri`.
fn every_weekday(words: Words) -> Option<Found> {
    let (mut used, every) = interval(words);
    let mut days = Weekdays::new();
    loop {
        let has_and = !days.is_empty() && matches!(words.at(used), "and" | "&");
        let name = words.at(used + usize::from(has_and));
        let Some((day, _)) = weekday(name).or_else(|| weekday(name.trim_end_matches('s'))) else {
            break;
        };
        days = days.with(day);
        used += usize::from(has_and) + 1;
    }
    (!days.is_empty()).then(|| Found::repeat(used, Repeat::Weekly { every, days }))
}

/// `1st` for every month, `14 january` for every year.
fn every_date(words: Words, now: DateTime) -> Search {
    let Some(found) = find_day(words, true, now)? else {
        return Ok(None);
    };
    let repeat = match found.day {
        Some(Day::OfMonth(_)) => period("month", Interval::ONE),
        Some(Day::OfYear { .. }) => period("year", Interval::ONE),
        _ => None,
    };
    Ok(repeat.is_some().then_some(Found { repeat, ..found }))
}
