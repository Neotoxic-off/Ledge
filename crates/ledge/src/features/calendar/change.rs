//! What an item becomes with another title or another date. What it is and how it repeats stay,
//! unless the new date says how it repeats.

use jiff::civil::{Date, DateTime, Time};
use ledge_core::{
    agenda::{Item, Kind},
    schedule::{Repeat, Schedule, Weekdays},
    switch::Switch,
    text::{CharLimit, sanitize},
    when::{WhenError, parse},
};

const MAX_TITLE: CharLimit = CharLimit(200);

/// Why a change is not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NoTitle,
    /// These words are not about a date.
    NotADate(String),
    AlarmWithoutTime,
    When(WhenError),
}

impl Refusal {
    pub fn sentence(&self) -> String {
        match self {
            Self::NoTitle => "Type a title".to_owned(),
            Self::NotADate(words) => format!("“{words}” is not a date or a time"),
            Self::AlarmWithoutTime => "An alarm needs a time".to_owned(),
            Self::When(error) => error.to_string(),
        }
    }
}

/// `31/12/2026 15:00-16:30`, which the parser reads back.
pub fn written(schedule: &Schedule) -> String {
    let date = schedule.date.strftime("%d/%m/%Y").to_string();
    let time = |time: Time| time.strftime("%H:%M").to_string();
    match (schedule.time, schedule.end) {
        (Some(start), Some(end)) => format!("{date} {}-{}", time(start), time(end)),
        (Some(start), None) => format!("{date} {}", time(start)),
        (None, _) => date,
    }
}

/// The title is taken as it is: only the date goes through the parser.
pub fn changed(item: &Item, title: &str, when: &str, now: DateTime) -> Result<Item, Refusal> {
    let title = sanitize(title, MAX_TITLE).trim().to_owned();
    if title.is_empty() {
        return Err(Refusal::NoTitle);
    }
    // What was not touched stays exact, seconds and first day included.
    if when.trim() == written(&item.schedule) {
        return Ok(Item {
            title,
            ..item.clone()
        });
    }
    let mut schedule = read_schedule(&item.schedule, when, now)?;
    if !item.kind.takes_time() {
        schedule.end = None;
    }
    let is_alarm = item.kind == Kind::Alarm;
    if is_alarm && schedule.time.is_none() {
        return Err(Refusal::AlarmWithoutTime);
    }
    Ok(Item {
        title,
        schedule,
        kind: item.kind.clone(),
        // An alarm that rang is off: with a new time it rings again.
        switch: if is_alarm { Switch::On } else { item.switch },
    })
}

fn read_schedule(known: &Schedule, when: &str, now: DateTime) -> Result<Schedule, Refusal> {
    let entry = parse(when, now).map_err(|error| match error {
        WhenError::Empty => Refusal::When(WhenError::NoDate),
        error => Refusal::When(error),
    })?;
    if !entry.title.is_empty() {
        return Err(Refusal::NotADate(entry.title));
    }
    let latest = entry.schedule;
    if latest.repeat != Repeat::Never {
        return Ok(latest);
    }
    let moved = Schedule {
        repeat: if latest.date == known.date {
            known.repeat
        } else {
            repeat_from(known.repeat, latest.date)
        },
        ..latest
    };
    Ok(Schedule {
        date: moved.day_from(moved.date).unwrap_or(moved.date),
        ..moved
    })
}

/// The same recurrence, for something that now starts on `date`.
fn repeat_from(repeat: Repeat, date: Date) -> Repeat {
    match repeat {
        Repeat::Monthly { every, .. } => Repeat::Monthly {
            every,
            day: date.day(),
        },
        Repeat::Weekly { every, days } if days.len() == 1 => Repeat::Weekly {
            every,
            days: Weekdays::new().with(date.weekday()),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use ledge_core::schedule::Interval;

    use super::*;

    const EVERY: Interval = Interval::ONE;

    fn now() -> DateTime {
        date(2026, 12, 30).at(10, 0, 0, 0)
    }

    fn item(kind: Kind, repeat: Repeat) -> Item {
        Item {
            title: "Dentist".to_owned(),
            schedule: Schedule {
                date: date(2027, 1, 4),
                time: Some(Time::constant(15, 0, 20, 0)),
                end: None,
                repeat,
            },
            kind,
            switch: Switch::Off,
        }
    }

    #[test]
    fn a_new_title_is_never_read_as_a_date() -> Result<(), Refusal> {
        let before = item(Kind::Event, Repeat::Never);
        let when = written(&before.schedule);
        assert_eq!(when, "04/01/2027 15:00");
        let after = changed(&before, " Friday 13 at 8:00 ", &when, now())?;
        assert_eq!(after.title, "Friday 13 at 8:00");
        assert_eq!(after.schedule, before.schedule);
        assert_eq!(after.switch, Switch::Off);
        Ok(())
    }

    #[test]
    fn what_repeats_follows_its_new_date() -> Result<(), Refusal> {
        let monday = Weekdays::new().with(date(2027, 1, 4).weekday());
        let tuesday = Weekdays::new().with(date(2027, 1, 5).weekday());
        let weekly = |days| Repeat::Weekly { every: EVERY, days };
        let monthly = |day| Repeat::Monthly { every: EVERY, day };
        let cases = [
            (Repeat::Never, Repeat::Never),
            (monthly(4), monthly(5)),
            (weekly(monday), weekly(tuesday)),
        ];
        for (before, expected) in cases {
            let after = changed(&item(Kind::Event, before), "a", "05/01/2027 9:30", now())?;
            assert_eq!(after.schedule.repeat, expected);
            assert_eq!(after.schedule.date, date(2027, 1, 5));
            assert_eq!(after.schedule.time, Some(Time::constant(9, 30, 0, 0)));
        }
        Ok(())
    }

    #[test]
    fn an_end_is_written_read_back_and_taken_away() -> Result<(), Refusal> {
        let before = item(Kind::Event, Repeat::Never);
        let longer = changed(&before, "a", "04/01/2027 15:00-16:30", now())?;
        assert_eq!(longer.schedule.end, Some(Time::constant(16, 30, 0, 0)));
        assert_eq!(written(&longer.schedule), "04/01/2027 15:00-16:30");
        let shorter = changed(&longer, "a", "04/01/2027 15:00", now())?;
        assert_eq!(shorter.schedule.end, None);
        Ok(())
    }

    #[test]
    fn another_time_keeps_the_last_day_of_the_month() -> Result<(), Refusal> {
        let last_day = Repeat::Monthly {
            every: EVERY,
            day: 31,
        };
        let mut before = item(Kind::Event, last_day);
        before.schedule.date = date(2027, 2, 28);
        let after = changed(&before, "a", "28/02/2027 9:00", now())?;
        assert_eq!(after.schedule.repeat, last_day);
        Ok(())
    }

    #[test]
    fn an_alarm_with_a_new_time_rings_again() -> Result<(), Refusal> {
        let alarm = item(Kind::Alarm, Repeat::Never);
        let after = changed(&alarm, "up", "05/01/2027 7:00", now())?;
        assert_eq!(after.switch, Switch::On);
        let refused = changed(&alarm, "up", "05/01/2027", now());
        assert_eq!(refused, Err(Refusal::AlarmWithoutTime));
        Ok(())
    }

    #[test]
    fn what_is_not_understood_is_refused() {
        let before = item(Kind::Event, Repeat::Never);
        let refused = |title, when| changed(&before, title, when, now()).err();
        assert_eq!(refused(" ", "tomorrow"), Some(Refusal::NoTitle));
        assert_eq!(refused("a", " "), Some(Refusal::When(WhenError::NoDate)));
        assert!(matches!(
            refused("a", "05/01/2027 blue"),
            Some(Refusal::NotADate(_))
        ));
    }
}
