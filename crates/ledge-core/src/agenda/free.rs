//! The time that is left between the entries of a day.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time};

use super::Agenda;

/// Nobody plans anything outside these hours.
pub const DAY_START: Time = Time::constant(8, 0, 0, 0);
pub const DAY_END: Time = Time::constant(22, 0, 0, 0);
/// How long an entry without an end takes.
const ASSUMED_MINUTES: i64 = 60;
/// A shorter gap is of no use.
const SHORTEST_MINUTES: i64 = 15;

/// Something that takes time. It may start before the day, or end after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy {
    pub start: DateTime,
    pub end: Option<DateTime>,
}

impl Busy {
    fn end(self) -> DateTime {
        self.end
            .unwrap_or_else(|| self.start.saturating_add(ASSUMED_MINUTES.minutes()))
    }
}

/// A part of the waking hours of one day without any entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeTime {
    pub start: Time,
    pub end: Time,
}

impl FreeTime {
    #[must_use]
    pub fn minutes(self) -> i64 {
        self.end.duration_since(self.start).as_mins()
    }
}

/// The free parts of `day` in order, without what is already over at `now`.
#[must_use]
pub fn free_times(mut busy: Vec<Busy>, day: Date, now: DateTime) -> Vec<FreeTime> {
    let night = day.to_datetime(DAY_END);
    let mut free_from = day.to_datetime(DAY_START).max(now);
    let mut found = Vec::new();
    let mut keep = |start: DateTime, end: DateTime| {
        if start >= end {
            return;
        }
        let free = FreeTime {
            start: start.time(),
            end: end.time(),
        };
        if free.minutes() >= SHORTEST_MINUTES {
            found.push(free);
        }
    };
    busy.sort_by_key(|entry| entry.start);
    for entry in busy {
        let end = entry.end();
        if end <= entry.start || end <= free_from {
            continue;
        }
        keep(free_from, entry.start.min(night));
        free_from = end;
    }
    keep(free_from, night);
    found
}

impl Agenda {
    /// The free parts of a day. Alarms and bills are moments: they take no time.
    #[must_use]
    pub fn free_on(&self, day: Date, now: DateTime) -> Vec<FreeTime> {
        // What started on the day before can last until the morning.
        let busy = [day.yesterday().ok(), Some(day)]
            .into_iter()
            .flatten()
            .flat_map(|date| self.on_day(date).map(move |(_, item)| (date, item)))
            .filter(|(_, item)| item.kind.takes_time())
            .filter_map(|(date, item)| {
                let start = date.to_datetime(item.schedule.time?);
                let end = item.schedule.end_after(start);
                Some(Busy { start, end })
            })
            .collect();
        free_times(busy, day, now)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::agenda::Kind;
    use crate::schedule::{Repeat, Schedule};

    const DAY: Date = date(2027, 1, 5);
    const DAY_BEFORE: DateTime = date(2027, 1, 4).at(12, 0, 0, 0);

    fn at(hour: i8, minute: i8) -> DateTime {
        DAY.at(hour, minute, 0, 0)
    }

    fn busy(start: DateTime, end: DateTime) -> Busy {
        Busy {
            start,
            end: Some(end),
        }
    }

    fn free(start: (i8, i8), end: (i8, i8)) -> FreeTime {
        FreeTime {
            start: Time::constant(start.0, start.1, 0, 0),
            end: Time::constant(end.0, end.1, 0, 0),
        }
    }

    #[test]
    fn an_empty_day_is_free_during_the_waking_hours() {
        let whole = [free((8, 0), (22, 0))];
        assert_eq!(free_times(Vec::new(), DAY, DAY_BEFORE), whole);
        assert_eq!(whole[0].minutes(), 14 * 60);
    }

    #[test]
    fn overlapping_entries_count_once() {
        let entries = vec![
            busy(at(11, 0), at(11, 30)),
            busy(at(10, 0), at(13, 0)),
            busy(at(12, 30), at(14, 0)),
        ];
        let expected = [free((8, 0), (10, 0)), free((14, 0), (22, 0))];
        assert_eq!(free_times(entries, DAY, DAY_BEFORE), expected);
    }

    #[test]
    fn an_entry_without_an_end_takes_one_hour() {
        let entry = Busy {
            start: at(9, 30),
            end: None,
        };
        let expected = [free((8, 0), (9, 30)), free((10, 30), (22, 0))];
        assert_eq!(free_times(vec![entry], DAY, DAY_BEFORE), expected);
    }

    #[test]
    fn entries_over_midnight_count_on_both_days() {
        let from_yesterday = busy(date(2027, 1, 4).at(23, 0, 0, 0), at(9, 0));
        let until_tomorrow = busy(at(21, 0), date(2027, 1, 6).at(2, 0, 0, 0));
        let expected = [free((9, 0), (21, 0))];
        let entries = vec![until_tomorrow, from_yesterday];
        assert_eq!(free_times(entries, DAY, DAY_BEFORE), expected);
    }

    #[test]
    fn today_counts_from_now() {
        let entries = || vec![busy(at(9, 0), at(10, 0)), busy(at(15, 0), at(16, 0))];
        let found = |now| free_times(entries(), DAY, now);
        assert_eq!(
            found(at(13, 20)),
            [free((13, 20), (15, 0)), free((16, 0), (22, 0))]
        );
        assert_eq!(found(at(15, 30)), [free((16, 0), (22, 0))]);
        assert_eq!(found(at(22, 30)), []);
        assert_eq!(found(date(2027, 1, 6).at(9, 0, 0, 0)), []);
    }

    #[test]
    fn short_gaps_and_entries_of_the_night_are_ignored() {
        let entries = vec![
            busy(at(5, 0), at(6, 0)),
            busy(at(8, 10), at(12, 0)),
            busy(at(12, 15), at(21, 50)),
            busy(at(23, 0), at(23, 30)),
        ];
        let expected = [free((12, 0), (12, 15))];
        assert_eq!(free_times(entries, DAY, DAY_BEFORE), expected);
    }

    #[test]
    fn alarms_take_no_time() {
        let mut agenda = Agenda::default();
        let mut add = |hour, kind| {
            let schedule = Schedule {
                date: DAY,
                time: Some(Time::constant(hour, 0, 0, 0)),
                end: None,
                repeat: Repeat::Never,
            };
            agenda.add("entry".into(), schedule, kind);
        };
        add(9, Kind::Alarm);
        add(20, Kind::Event);
        let expected = [free((8, 0), (20, 0)), free((21, 0), (22, 0))];
        assert_eq!(agenda.free_on(DAY, DAY_BEFORE), expected);
    }

    #[test]
    fn a_known_end_counts_even_on_the_next_morning() {
        let mut agenda = Agenda::default();
        let night = Schedule {
            end: Some(Time::constant(9, 0, 0, 0)),
            ..Schedule::once(date(2027, 1, 4), Some(Time::constant(23, 0, 0, 0)))
        };
        let meeting = Schedule {
            end: Some(Time::constant(12, 30, 0, 0)),
            ..Schedule::once(DAY, Some(Time::constant(10, 0, 0, 0)))
        };
        agenda.add("night".into(), night, Kind::Event);
        agenda.add("meeting".into(), meeting, Kind::Event);
        let expected = [free((9, 0), (10, 0)), free((12, 30), (22, 0))];
        assert_eq!(agenda.free_on(DAY, DAY_BEFORE), expected);
    }
}
