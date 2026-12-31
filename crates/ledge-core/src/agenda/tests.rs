//! Tests of the agenda.

use jiff::civil::{Time, Weekday, date};

use super::*;
use crate::schedule::{Interval, Repeat, Weekdays};
use crate::testing::TestResult;

const DAILY: Repeat = Repeat::Daily {
    every: Interval::ONE,
};

fn at(hour: i8, minute: i8, repeat: Repeat) -> Schedule {
    Schedule {
        date: date(2026, 1, 1),
        end: None,
        time: Some(Time::constant(hour, minute, 0, 0)),
        repeat,
    }
}

fn january(day: i8, hour: i8, minute: i8) -> DateTime {
    date(2026, 1, day).at(hour, minute, 0, 0)
}

fn price(amount: &str, currency: &str) -> Result<Money, MoneyError> {
    Money::parse(amount, Currency::parse(currency)?)
}

#[test]
fn upcoming_lists_active_items_soonest_first() {
    let mut agenda = Agenda::default();
    let late = agenda.add("late".into(), at(18, 0, DAILY), Kind::Reminder);
    let soon = agenda.add("soon".into(), at(9, 0, DAILY), Kind::Alarm);
    let off = agenda.add("off".into(), at(8, 0, DAILY), Kind::Alarm);
    if let Some(item) = agenda.get_mut(off) {
        item.switch = Switch::Off;
    }
    let next = |hour| {
        let found = agenda.upcoming(january(5, hour, 0));
        found.iter().map(|o| o.id).collect::<Vec<_>>()
    };
    assert_eq!(next(8), [soon, late]);
    assert_eq!(next(10), [late, soon]);
    assert_eq!(agenda.on_day(date(2026, 1, 5)).count(), 3);
    assert_eq!(agenda.on_day(date(2025, 1, 5)).count(), 0);
}

#[test]
fn due_between_excludes_the_start_and_includes_the_end() {
    let mut agenda = Agenda::default();
    agenda.add("a".into(), at(9, 0, DAILY), Kind::Event);
    let day = |day| january(day, 9, 0);
    let found = agenda.due_between(day(2), day(4));
    let days: Vec<DateTime> = found.iter().map(|o| o.at).collect();
    assert_eq!(days, [day(3), day(4)]);
    assert_eq!(agenda.due_between(day(4), day(2)), []);
}

#[test]
fn poll_separates_due_from_missed_after_sleep() {
    let mut agenda = Agenda::default();
    let morning = agenda.add("morning".into(), at(9, 0, DAILY), Kind::Alarm);
    let noon = agenda.add("noon".into(), at(12, 0, DAILY), Kind::Reminder);
    assert_eq!(agenda.poll(january(1, 8, 0)), Poll::default());
    let occurrence = |at, id| Occurrence { at, id };
    let expected = Poll {
        due: vec![occurrence(january(4, 12, 0), noon)],
        missed: vec![
            occurrence(january(3, 12, 0), noon),
            occurrence(january(4, 9, 0), morning),
        ],
    };
    assert_eq!(agenda.poll(january(4, 12, 1)), expected);
    assert_eq!(agenda.poll(january(4, 12, 1)), Poll::default());
}

#[test]
fn poll_does_not_ring_twice_at_the_end_of_summer_time() {
    let mut agenda = Agenda::default();
    agenda.add("a".into(), at(2, 30, DAILY), Kind::Alarm);
    let polls = [
        (2, 0, 0),
        (2, 30, 1),
        (2, 59, 0),
        (2, 0, 0),
        (2, 30, 0),
        (3, 1, 0),
    ];
    for (hour, minute, expected) in polls {
        let now = date(2026, 10, 25).at(hour, minute, 0, 0);
        assert_eq!(agenda.poll(now).due.len(), expected, "{now}");
    }
}

#[test]
fn poll_starts_again_when_the_clock_is_corrected() {
    let mut agenda = Agenda::default();
    agenda.add("a".into(), at(9, 0, DAILY), Kind::Alarm);
    agenda.poll(january(20, 8, 0));
    agenda.poll(january(10, 8, 59));
    assert_eq!(agenda.poll(january(10, 9, 0)).due.len(), 1);
}

#[test]
fn monthly_totals_convert_periods_per_currency() -> TestResult {
    let every = Interval::ONE;
    let quarter = Interval::new(3).ok_or("zero")?;
    let days = Weekdays::default().with(Weekday::Monday);
    let prices = [
        ("12", "EUR", Repeat::Monthly { every, day: 1 }),
        ("120", "EUR", Repeat::Yearly { every }),
        (
            "30",
            "EUR",
            Repeat::Monthly {
                every: quarter,
                day: 1,
            },
        ),
        ("3", "USD", Repeat::Weekly { every, days }),
        ("500", "GBP", Repeat::Never),
    ];
    let mut agenda = Agenda::default();
    for (amount, currency, repeat) in prices {
        let kind = Kind::Subscription(price(amount, currency)?);
        agenda.add(amount.into(), at(9, 0, repeat), kind);
    }
    let totals: Vec<String> = agenda
        .monthly_totals()
        .iter()
        .map(Money::to_string)
        .collect();
    assert_eq!(totals, ["€32.00", "$13.00"]);
    Ok(())
}

#[test]
fn agenda_survives_json_and_ids_stay_unique() -> TestResult {
    let mut agenda = Agenda::default();
    let bill = Kind::Bill(price("1", "EUR")?);
    let first = agenda.add("a".into(), at(9, 0, DAILY), bill);
    let second = agenda.add("b".into(), at(9, 0, DAILY), Kind::Event);
    let mut loaded: Agenda = serde_json::from_str(&serde_json::to_string(&agenda)?)?;
    assert_eq!(loaded, agenda);
    assert!(loaded.remove(first).is_some());
    assert!(loaded.get(first).is_none());
    let third = loaded.add("c".into(), at(9, 0, DAILY), Kind::Event);
    assert_ne!(third, second);
    Ok(())
}
