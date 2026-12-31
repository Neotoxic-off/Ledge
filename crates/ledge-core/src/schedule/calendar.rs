//! Small operations on dates.

use jiff::ToSpan;
use jiff::civil::Date;

pub(super) const DAYS_IN_WEEK: i32 = 7;
pub(super) const MONTHS_IN_YEAR: i32 = 12;

pub(crate) fn add_days(date: Date, days: i32) -> Option<Date> {
    let span = 1.day().checked_mul(i64::from(days)).ok()?;
    date.checked_add(span).ok()
}

pub(crate) fn monday_of(date: Date) -> Option<Date> {
    add_days(date, -i32::from(date.weekday().to_monday_zero_offset()))
}

pub(super) fn days_between(from: Date, to: Date) -> Option<i32> {
    from.until(to).ok().map(|span| span.get_days())
}

/// Months since year 0.
pub(super) fn month_number(date: Date) -> i32 {
    i32::from(date.year()) * MONTHS_IN_YEAR + i32::from(date.month()) - 1
}

/// A day of the month `month_number`, or the last day when the month is shorter.
pub(super) fn day_in_month(month_number: i32, day: i8) -> Option<Date> {
    let year = i16::try_from(month_number.div_euclid(MONTHS_IN_YEAR)).ok()?;
    let month = i8::try_from(month_number.rem_euclid(MONTHS_IN_YEAR)).ok()? + 1;
    let first = Date::new(year, month, 1).ok()?;
    Date::new(year, month, day.clamp(1, first.days_in_month())).ok()
}
