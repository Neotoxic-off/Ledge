//! Turns what was typed into the first day that is still to come.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime};

use super::found::{Day, Found};
use crate::schedule::{Interval, Repeat, Schedule, Weekdays};

const MONTHS_TO_TRY: i64 = 12;
/// 29 February can be eight years away.
const YEARS_TO_TRY: i16 = 8;

/// `None` when nothing was typed about the date, or when it is out of the calendar.
pub(super) fn resolve(known: &Found, now: DateTime) -> Option<Schedule> {
    if known.day.is_none() && known.time.is_none() && known.repeat.is_none() {
        return None;
    }
    let time = known.time.or(known.usual_time);
    let has_passed = time.is_some_and(|time| time <= now.time());
    let earliest = if has_passed {
        now.date().tomorrow().ok()?
    } else {
        now.date()
    };
    let date = first_date(known, earliest)?;
    let schedule = Schedule {
        date,
        time,
        end: known.end.filter(|end| Some(*end) != time),
        repeat: complete_repeat(known, date),
    };
    Some(Schedule {
        date: schedule.day_from(date)?,
        ..schedule
    })
}

fn first_date(known: &Found, earliest: Date) -> Option<Date> {
    let repeats_monthly = matches!(known.repeat, Some(Repeat::Monthly { .. }));
    let every = Interval::ONE;
    match known.day {
        None => Some(earliest),
        Some(Day::On(date)) => Some(date),
        Some(Day::Weekday(day)) => {
            let days = Weekdays::new().with(day);
            first_day_of(Repeat::Weekly { every, days }, earliest)
        }
        Some(Day::OfMonth(day)) if repeats_monthly => {
            first_day_of(Repeat::Monthly { every, day }, earliest)
        }
        Some(Day::OfMonth(day)) => (0..MONTHS_TO_TRY)
            .filter_map(|months| earliest.first_of_month().checked_add(months.months()).ok())
            .filter_map(|month| Date::new(month.year(), month.month(), day).ok())
            .find(|date| *date >= earliest),
        Some(Day::OfYear { month, day }) => (0..=YEARS_TO_TRY)
            .filter_map(|years| Date::new(earliest.year() + years, month, day).ok())
            .find(|date| *date >= earliest),
    }
}

fn first_day_of(repeat: Repeat, earliest: Date) -> Option<Date> {
    let schedule = Schedule {
        date: earliest,
        time: None,
        end: None,
        repeat,
    };
    schedule.day_from(earliest)
}

/// Fills in the weekday or the day of the month that the recurrence takes from the date.
fn complete_repeat(known: &Found, date: Date) -> Repeat {
    match known.repeat.unwrap_or_default() {
        Repeat::Weekly { every, days } if days.is_empty() => Repeat::Weekly {
            every,
            days: days.with(date.weekday()),
        },
        Repeat::Monthly { every, .. } => Repeat::Monthly {
            every,
            day: match known.day {
                Some(Day::OfMonth(day)) => day,
                _ => date.day(),
            },
        },
        complete => complete,
    }
}
