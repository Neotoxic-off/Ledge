//! Tests of dates and recurrences.

use jiff::civil::{Weekday, date};

use super::*;
use crate::testing::TestResult;

const DAILY: Repeat = Repeat::Daily {
    every: Interval::ONE,
};
const NEW_YEAR: Date = date(2026, 1, 1);

fn assert_days(start: Date, repeat: Repeat, from: Date, expected: [&str; 3]) {
    let schedule = Schedule {
        date: start,
        time: None,
        end: None,
        repeat,
    };
    let days: Vec<String> = schedule
        .occurrences(from.at(0, 0, 0, 0))
        .take(expected.len())
        .map(|at| at.date().to_string())
        .collect();
    assert_eq!(days, expected, "{repeat:?}");
}

#[test]
fn monthly_keeps_the_31st_and_yearly_the_29th() -> TestResult {
    let end_of_month = Repeat::Monthly {
        every: Interval::ONE,
        day: 31,
    };
    let february = ["2026-02-28", "2026-03-31", "2026-04-30"];
    assert_days(date(2026, 1, 31), end_of_month, date(2026, 2, 1), february);
    let quarterly = Repeat::Monthly {
        every: Interval::new(3).ok_or("zero")?,
        day: 15,
    };
    let quarters = ["2026-04-15", "2026-07-15", "2026-10-15"];
    assert_days(date(2026, 1, 15), quarterly, date(2026, 1, 16), quarters);
    let yearly = Repeat::Yearly {
        every: Interval::ONE,
    };
    let leap = ["2027-02-28", "2028-02-29", "2029-02-28"];
    assert_days(date(2024, 2, 29), yearly, date(2027, 1, 1), leap);
    Ok(())
}

#[test]
fn intervals_count_from_the_first_day() -> TestResult {
    let every_third_day = Repeat::Daily {
        every: Interval::new(3).ok_or("zero")?,
    };
    let days = ["2026-01-07", "2026-01-10", "2026-01-13"];
    assert_days(NEW_YEAR, every_third_day, date(2026, 1, 5), days);
    let fortnightly = Repeat::Weekly {
        every: Interval::new(2).ok_or("zero")?,
        days: Weekdays::default()
            .with(Weekday::Monday)
            .with(Weekday::Friday),
    };
    let wednesday = date(2026, 1, 7);
    let weeks = ["2026-01-09", "2026-01-19", "2026-01-23"];
    assert_days(wednesday, fortnightly, NEW_YEAR, weeks);
    assert_eq!(Interval::new(0), None);
    Ok(())
}

#[test]
fn next_from_takes_the_time_into_account() {
    let schedule = Schedule {
        date: NEW_YEAR,
        time: Some(Time::constant(15, 0, 0, 0)),
        end: None,
        repeat: DAILY,
    };
    let at = date(2026, 1, 3).at(15, 0, 0, 0);
    assert_eq!(schedule.next_from(at), Some(at));
    let next = schedule.next_from(date(2026, 1, 3).at(15, 0, 0, 1));
    assert_eq!(next, Some(date(2026, 1, 4).at(15, 0, 0, 0)));
}

#[test]
fn once_does_not_come_back() {
    let schedule = Schedule::once(NEW_YEAR, None);
    assert!(schedule.is_on(NEW_YEAR));
    assert!(!schedule.is_on(date(2025, 12, 31)));
    assert_eq!(schedule.next_from(date(2026, 1, 2).at(0, 0, 0, 0)), None);
}

#[test]
fn no_weekday_and_the_end_of_time_give_nothing() {
    let never = Schedule {
        repeat: Repeat::Weekly {
            every: Interval::ONE,
            days: Weekdays::default(),
        },
        ..Schedule::once(NEW_YEAR, None)
    };
    assert_eq!(never.day_from(NEW_YEAR), None);
    let last_day = Schedule {
        repeat: DAILY,
        ..Schedule::once(date(9999, 12, 31), None)
    };
    assert_eq!(last_day.occurrences(DateTime::MIN).count(), 1);
}

#[test]
fn schedule_survives_json() -> TestResult {
    let schedule = Schedule {
        date: NEW_YEAR,
        time: Some(ALL_DAY_TIME),
        end: None,
        repeat: Repeat::Weekly {
            every: Interval::ONE,
            days: Weekdays::WORKDAYS,
        },
    };
    let text = serde_json::to_string(&schedule)?;
    assert_eq!(serde_json::from_str::<Schedule>(&text)?, schedule);
    assert_eq!(Weekdays::WORKDAYS.len(), 5);
    Ok(())
}
