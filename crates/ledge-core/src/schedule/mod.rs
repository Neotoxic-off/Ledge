//! Dates and recurrences, in local civil time.

mod calendar;
mod repeat;
#[cfg(test)]
mod tests;

use std::iter::successors;

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time};
use serde::{Deserialize, Serialize};

pub(crate) use calendar::{add_days, monday_of};
pub use repeat::{Interval, Repeat, Weekdays};

/// When something without a time is announced.
pub const ALL_DAY_TIME: Time = Time::constant(9, 0, 0, 0);

/// First day, optional times and recurrence of something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub date: Date,
    pub time: Option<Time>,
    /// When it ends. At the time of its start or before it, that is on the next day.
    #[serde(default)]
    pub end: Option<Time>,
    pub repeat: Repeat,
}

impl Schedule {
    #[must_use]
    pub const fn once(date: Date, time: Option<Time>) -> Self {
        Self {
            date,
            time,
            end: None,
            repeat: Repeat::Never,
        }
    }

    /// The end of the occurrence that starts at `start`, when it is known.
    #[must_use]
    pub fn end_after(&self, start: DateTime) -> Option<DateTime> {
        let end = start.date().to_datetime(self.end?);
        if end > start {
            Some(end)
        } else {
            end.checked_add(1.day()).ok()
        }
    }

    /// First occurrence at `from` or later.
    #[must_use]
    pub fn next_from(&self, from: DateTime) -> Option<DateTime> {
        let time = self.time.unwrap_or(ALL_DAY_TIME);
        let day = if from.time() > time {
            from.date().tomorrow().ok()?
        } else {
            from.date()
        };
        Some(self.day_from(day)?.to_datetime(time))
    }

    /// Every occurrence at `from` or later, in order. Endless for a recurrence.
    pub fn occurrences(&self, from: DateTime) -> impl Iterator<Item = DateTime> + use<> {
        let schedule = *self;
        successors(schedule.next_from(from), move |previous| {
            schedule.next_from(previous.checked_add(1.nanosecond()).ok()?)
        })
    }

    #[must_use]
    pub fn is_on(&self, date: Date) -> bool {
        date >= self.date && self.day_from(date) == Some(date)
    }

    /// First day of the schedule on `day` or after it.
    #[must_use]
    pub fn day_from(&self, day: Date) -> Option<Date> {
        self.repeat.day_from(self.date, day.max(self.date))
    }
}
