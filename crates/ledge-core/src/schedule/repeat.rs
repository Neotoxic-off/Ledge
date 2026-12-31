//! Recurrences, and the days they give.

use std::num::NonZeroU16;

use jiff::civil::{Date, Weekday};
use serde::{Deserialize, Serialize};

use super::calendar::{
    DAYS_IN_WEEK, MONTHS_IN_YEAR, add_days, day_in_month, days_between, monday_of, month_number,
};

/// A set of weekdays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Weekdays(u8);

impl Weekdays {
    /// Monday to Friday.
    pub const WORKDAYS: Self = Self(0b001_1111);
    pub const WEEKEND: Self = Self(0b110_0000);
    pub const EVERY_DAY: Self = Self(0b111_1111);

    /// The empty set.
    #[must_use]
    pub const fn new() -> Self {
        Self(0)
    }

    #[must_use]
    pub const fn with(self, day: Weekday) -> Self {
        Self(self.0 | 1 << day.to_monday_zero_offset())
    }

    #[must_use]
    pub const fn contains(self, day: Weekday) -> bool {
        self.0 & (1 << day.to_monday_zero_offset()) != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub const fn len(self) -> u32 {
        (self.0 & Self::EVERY_DAY.0).count_ones()
    }
}

/// `Interval` 2 means every second day, week, month or year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Interval(NonZeroU16);

impl Interval {
    pub const ONE: Self = Self(NonZeroU16::MIN);

    /// `None` for 0.
    #[must_use]
    pub fn new(count: u16) -> Option<Self> {
        NonZeroU16::new(count).map(Self)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0.get()
    }

    fn step(self) -> i32 {
        i32::from(self.get())
    }

    /// The first multiple of the interval that is not below `count`.
    fn round_up(self, count: i32) -> i32 {
        let step = self.step();
        (count + step - 1) / step * step
    }
}

/// How something comes back after its first day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Repeat {
    #[default]
    Never,
    Daily {
        every: Interval,
    },
    Weekly {
        every: Interval,
        days: Weekdays,
    },
    /// `day` is kept apart from the first day so that the 31st survives short months.
    Monthly {
        every: Interval,
        day: i8,
    },
    Yearly {
        every: Interval,
    },
}

impl Repeat {
    /// First day on `day` or after it, for something that starts on `start`, which is not after `day`.
    pub(super) fn day_from(self, start: Date, day: Date) -> Option<Date> {
        match self {
            Self::Never => (day == start).then_some(day),
            Self::Daily { every } => add_days(start, every.round_up(days_between(start, day)?)),
            Self::Weekly { every, days } => weekly(start, day, every, days),
            Self::Monthly { every, day: wanted } => {
                let start_month = month_number(start);
                let late = every.round_up(month_number(day) - start_month);
                [late, late + every.step()]
                    .into_iter()
                    .filter_map(|months| day_in_month(start_month + months, wanted))
                    .find(|date| *date >= day)
            }
            Self::Yearly { every } => {
                let start_month = month_number(start);
                let late = every.round_up(i32::from(day.year() - start.year()));
                [late, late + every.step()]
                    .into_iter()
                    .map(|years| start_month + years * MONTHS_IN_YEAR)
                    .filter_map(|month| day_in_month(month, start.day()))
                    .find(|date| *date >= day)
            }
        }
    }
}

fn weekly(start: Date, day: Date, every: Interval, days: Weekdays) -> Option<Date> {
    let this_monday = monday_of(day)?;
    let weeks = days_between(monday_of(start)?, this_monday)? / DAYS_IN_WEEK;
    let week_in_cycle = weeks % every.step();
    if week_in_cycle == 0
        && let Some(found) = first_in_week(day, days)
    {
        return Some(found);
    }
    let weeks_to_wait = every.step() - week_in_cycle;
    first_in_week(add_days(this_monday, weeks_to_wait * DAYS_IN_WEEK)?, days)
}

/// The first wanted day from `day` to the Sunday of its week.
fn first_in_week(day: Date, days: Weekdays) -> Option<Date> {
    let days_left = DAYS_IN_WEEK - i32::from(day.weekday().to_monday_zero_offset());
    (0..days_left)
        .filter_map(|offset| add_days(day, offset))
        .find(|date| days.contains(date.weekday()))
}
