//! When something arrived, in a few characters.

use jiff::{Timestamp, tz::TimeZone};

use crate::hour::hour;

/// The hour for today, the day for the rest. `seconds` counts from 1970.
pub fn short_date(seconds: Option<i64>) -> String {
    let zone = TimeZone::system();
    let today = Timestamp::now().to_zoned_datetime(zone.clone()).date();
    let Some(time) = seconds.and_then(|seconds| Timestamp::from_second(seconds).ok()) else {
        return String::new();
    };
    let local = time.to_zoned_datetime(zone);
    if local.date() == today {
        hour(local.time())
    } else {
        local.strftime("%-d %b").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_without_a_date_shows_none() {
        assert_eq!(short_date(None), "");
        assert_eq!(short_date(Some(i64::MAX)), "");
    }

    #[test]
    fn an_old_entry_shows_its_day() {
        assert_eq!(short_date(Some(1_000_000_000)), "9 Sep");
    }
}
