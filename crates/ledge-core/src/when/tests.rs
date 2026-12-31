//! Tests of the natural entry.

use std::time::Duration;

use jiff::civil::{Weekday, date};
use proptest::prelude::*;

use super::*;
use crate::schedule::{Interval, Repeat, Weekdays};
use crate::testing::TestResult;

const EVERY: Interval = Interval::ONE;

/// The first column is typed on Wednesday 2026-12-30 at 10:00.
const DATES: &[(&str, &str)] = &[
    ("Dentist tomorrow 15:00", "Dentist|2026-12-31 15:00"),
    ("Call Sam next friday 3pm", "Call Sam|2027-01-08 15:00"),
    ("Call Sam friday 3 pm", "Call Sam|2027-01-01 15:00"),
    ("in 20 minutes", "|2026-12-30 10:20"),
    ("Tea in 1h30", "Tea|2026-12-30 11:30"),
    ("Pizza in half an hour", "Pizza|2026-12-30 10:30"),
    ("Party in 15 hours", "Party|2026-12-31 01:00"),
    ("Trip in 3 weeks 8:00", "Trip|2027-01-20 08:00"),
    ("Review in two months", "Review|2027-02-28"),
    ("2027-01-14 9:30", "|2027-01-14 09:30"),
    ("Visa 14/01/2027", "Visa|2027-01-14"),
    ("Lunch 9:30", "Lunch|2026-12-31 09:30"),
    ("Lunch 12:30", "Lunch|2026-12-30 12:30"),
    ("Lunch at noon", "Lunch|2026-12-30 12:00"),
    ("Standup wednesday 9:00", "Standup|2027-01-06 09:00"),
    ("Standup wednesday 11h", "Standup|2026-12-30 11:00"),
    ("Mum's birthday 14 January", "Mum's birthday|2027-01-14"),
    ("Mum, on the 14th of January 2028", "Mum|2028-01-14"),
    ("Launch Jan 14th, 2028 at 9", "Launch|2028-01-14 09:00"),
    ("Leap 29 feb", "Leap|2028-02-29"),
    ("Pay rent on the 31st", "Pay rent|2026-12-31"),
    ("Film tonight", "Film|2026-12-30 20:00"),
    ("Film tonight at 21:15", "Film|2026-12-30 21:15"),
    ("Bins day after tomorrow", "Bins|2027-01-01"),
    ("Taxes next month", "Taxes|2027-01-30"),
    (
        "Meet at 5 Main Street tomorrow",
        "Meet at 5 Main Street|2026-12-31",
    ),
    ("Meet at 5 tomorrow", "Meet|2026-12-31 05:00"),
    ("Buy sun cream tomorrow", "Buy sun cream|2026-12-31"),
    ("Call May on sat", "Call May|2027-01-02"),
    ("Gym 12am", "Gym|2026-12-31 00:00"),
];

const MONDAY: Weekdays = Weekdays::new().with(Weekday::Monday);
const FIRST_OF_MONTH: Repeat = Repeat::Monthly {
    every: EVERY,
    day: 1,
};
const LAST_OF_MONTH: Repeat = Repeat::Monthly {
    every: EVERY,
    day: 31,
};

const fn weekly(days: Weekdays) -> Repeat {
    Repeat::Weekly { every: EVERY, days }
}

const RECURRENCES: &[(&str, &str, Repeat)] = &[
    (
        "Rent every month on the 1st",
        "Rent|2027-01-01",
        FIRST_OF_MONTH,
    ),
    ("Rent every 31st", "Rent|2026-12-31", LAST_OF_MONTH),
    (
        "alarm 7:30 weekdays",
        "|2026-12-31 07:30",
        weekly(Weekdays::WORKDAYS),
    ),
    (
        "alarm 7 every weekend",
        "|2027-01-02 07:00",
        weekly(Weekdays::WEEKEND),
    ),
    (
        "Gym every mon, wed and fri 18:00",
        "Gym|2026-12-30 18:00",
        weekly(MONDAY.with(Weekday::Wednesday).with(Weekday::Friday)),
    ),
    (
        "Choir mondays 19:00",
        "Choir|2027-01-04 19:00",
        weekly(MONDAY),
    ),
    (
        "Pills daily 9:00",
        "Pills|2026-12-31 09:00",
        Repeat::Daily { every: EVERY },
    ),
    (
        "Birthday every 14 january",
        "Birthday|2027-01-14",
        Repeat::Yearly { every: EVERY },
    ),
];

const DURATIONS: &[(&str, Option<u64>)] = &[
    ("5", Some(300)),
    ("20 minutes", Some(1200)),
    ("1h30", Some(5400)),
    ("1h 5m 10s", Some(3910)),
    ("an hour and 5 minutes", Some(3900)),
    ("90s", Some(90)),
    ("half an hour", Some(1800)),
    ("", None),
    ("0 minutes", None),
    ("5 apples", None),
    ("99999999999999999999 h", None),
    ("99999 hours", None),
];

fn now() -> DateTime {
    date(2026, 12, 30).at(10, 0, 0, 0)
}

fn describe(entry: &Entry) -> String {
    let time = entry.schedule.time.map_or(String::new(), |time| {
        format!(" {:02}:{:02}", time.hour(), time.minute())
    });
    format!("{}|{}{time}", entry.title, entry.schedule.date)
}

#[test]
fn parse_finds_the_title_the_date_and_the_time() -> TestResult {
    for (input, expected) in DATES {
        let entry = parse(input, now()).map_err(|error| format!("{input}: {error}"))?;
        assert_eq!(describe(&entry), *expected, "{input}");
    }
    Ok(())
}

#[test]
fn parse_finds_recurrences() -> TestResult {
    for (input, expected, repeat) in RECURRENCES {
        let entry = parse(input, now())?;
        assert_eq!(describe(&entry), *expected, "{input}");
        assert_eq!(entry.schedule.repeat, *repeat, "{input}");
    }
    Ok(())
}

#[test]
fn parse_finds_intervals() -> TestResult {
    let bins = parse("Bins every other week on tuesday", now())?;
    assert_eq!(describe(&bins), "Bins|2027-01-05");
    let every = Interval::new(2).ok_or("zero")?;
    let days = Weekdays::new().with(Weekday::Tuesday);
    assert_eq!(bins.schedule.repeat, Repeat::Weekly { every, days });
    let plants = parse("Water plants every 3 days", now())?;
    assert_eq!(describe(&plants), "Water plants|2026-12-30");
    Ok(())
}

#[test]
fn parse_finds_the_kind() -> TestResult {
    let cases = [
        ("alarm 7:30", EntryKind::Alarm, ""),
        (
            "Remind me to call Bob tomorrow",
            EntryKind::Reminder,
            "call Bob",
        ),
        ("Reminder: stretch in 5 min", EntryKind::Reminder, "stretch"),
        ("Alarming news tomorrow", EntryKind::Event, "Alarming news"),
    ];
    for (input, kind, title) in cases {
        let entry = parse(input, now())?;
        assert_eq!((entry.kind, entry.title.as_str()), (kind, title), "{input}");
    }
    Ok(())
}

#[test]
fn parse_reports_what_is_wrong() {
    let date = |text: &str| WhenError::InvalidDate(text.into());
    let cases = [
        ("  ", WhenError::Empty),
        ("Buy milk", WhenError::NoDate),
        ("Water every 2 hours", WhenError::NoDate),
        ("X 2027-02-30", date("2027-02-30")),
        ("X 30 february", date("30 february")),
        ("X 29 february 2027", date("29 february 2027")),
        ("X tomorrow 25:00", WhenError::InvalidTime("25:00".into())),
    ];
    for (input, expected) in cases {
        assert_eq!(parse(input, now()), Err(expected), "{input}");
    }
    let too_long = "a".repeat(MAX_LENGTH + 1);
    assert_eq!(parse(&too_long, now()), Err(WhenError::TooLong));
}

#[test]
fn parse_duration_reads_usual_forms() {
    for (input, expected) in DURATIONS {
        let expected = expected.map(Duration::from_secs);
        assert_eq!(parse_duration(input), expected, "{input}");
    }
}

const VOCABULARY: &[&str] = &[
    "every", "next", "the", "on", "at", "in", "31st", "30", "february", "2027", "monday", "mon",
    "and", "99999", "months", "years", "minutes", "15:00", "3", "pm", "tonight", "other",
    "weekday", "of", "é", "...",
];

proptest! {
    #[test]
    fn parse_never_panics(
        input in any::<String>(),
        words in prop::collection::vec(prop::sample::select(VOCABULARY), 0..9),
        year in 1_i16..=9999,
    ) {
        let end_of_year = date(year, 12, 31).at(23, 59, 59, 0);
        let a_year = Duration::from_hours(366 * 24);
        prop_assert!(parse_duration(&input).is_none_or(|duration| duration <= a_year));
        for text in [input, words.join(" ")] {
            if let Ok(entry) = parse(&text, end_of_year) {
                prop_assert!(entry.title.chars().count() <= MAX_TITLE.0);
                prop_assert!(entry.schedule.is_on(entry.schedule.date));
            }
        }
    }
}
