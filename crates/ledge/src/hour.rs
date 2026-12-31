//! An hour in words, the way the user reads it in Windows.

use std::sync::atomic::{AtomicBool, Ordering};

use jiff::civil::Time;
use ledge_win::language;

/// Off until Windows is asked, so that tests do not depend on the PC.
static HAS_TWELVE_HOURS: AtomicBool = AtomicBool::new(false);

/// Takes over the clock that the user chose in Windows.
pub fn follow_windows() {
    HAS_TWELVE_HOURS.store(language::has_twelve_hour_clock(), Ordering::Relaxed);
}

/// "15:05", or "3:05 PM".
pub fn hour(time: Time) -> String {
    write(time, HAS_TWELVE_HOURS.load(Ordering::Relaxed))
}

fn write(time: Time, has_twelve_hours: bool) -> String {
    let format = if has_twelve_hours {
        "%-I:%M %p"
    } else {
        "%H:%M"
    };
    time.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;

    use super::write;

    #[test]
    fn midnight_and_noon_are_twelve() {
        let at = |hour| write(time(hour, 5, 0, 0), true);
        let expected = ["12:05 AM", "12:05 PM", "3:05 PM"];
        assert_eq!([at(0), at(12), at(15)], expected);
        assert_eq!(write(time(0, 5, 0, 0), false), "00:05");
    }
}
