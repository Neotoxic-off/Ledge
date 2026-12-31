//! How the free time of a day is said.

use jiff::civil::{Date, DateTime, Time};
use ledge_core::agenda::{Agenda, DAY_END, DAY_START, FreeTime};

const MINUTES_IN_HOUR: i64 = 60;
/// The others are only counted.
const NAMED: usize = 2;

/// One line for a whole day, or `None` once its waking hours are over.
pub fn describe_day(free: &[FreeTime], day: Date, now: DateTime) -> Option<String> {
    if now >= day.to_datetime(DAY_END) {
        return None;
    }
    let whole = FreeTime {
        start: DAY_START.max(earliest(day, now)),
        end: DAY_END,
    };
    if free == [whole] {
        let is_whole_day = whole.start == DAY_START;
        let line = if is_whole_day {
            "Free all day"
        } else {
            "Free for the rest of the day"
        };
        return Some(line.to_owned());
    }
    if free.is_empty() {
        return Some("No free time".to_owned());
    }
    let total = free.iter().map(|gap| gap.minutes()).sum();
    let named: Vec<String> = free.iter().take(NAMED).map(|gap| spell(*gap)).collect();
    let others = match free.len().saturating_sub(NAMED) {
        0 => String::new(),
        count => format!(" and {count} more"),
    };
    let (length, named) = (describe_length(total), named.join(", "));
    Some(format!("{length} free: {named}{others}"))
}

/// The mark of one gap between the entries of a day.
pub fn describe_gap(gap: FreeTime, day: Date, now: DateTime) -> String {
    if is_current(gap, day, now) {
        format!("Free until {}", gap.end.strftime("%H:%M"))
    } else {
        format!("{} free", describe_length(gap.minutes()))
    }
}

/// The free time that comes first today, or `None` when there is no more.
pub fn describe_next(agenda: &Agenda, now: DateTime) -> Option<String> {
    let day = now.date();
    let next = *agenda.free_on(day, now).first()?;
    Some(if is_current(next, day, now) {
        describe_gap(next, day, now)
    } else {
        format!("Next free time: {}", spell(next))
    })
}

fn is_current(gap: FreeTime, day: Date, now: DateTime) -> bool {
    day.to_datetime(gap.start) <= now && now < day.to_datetime(gap.end)
}

/// The first moment of a day that is not over.
fn earliest(day: Date, now: DateTime) -> Time {
    if day == now.date() {
        now.time()
    } else {
        Time::MIN
    }
}

fn spell(gap: FreeTime) -> String {
    let (start, end) = (gap.start.strftime("%H:%M"), gap.end.strftime("%H:%M"));
    format!("{start} to {end}")
}

fn describe_length(minutes: i64) -> String {
    match (minutes / MINUTES_IN_HOUR, minutes % MINUTES_IN_HOUR) {
        (0, rest) => format!("{rest} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, rest) => format!("{hours} h {rest} min"),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use ledge_core::{
        agenda::Kind,
        schedule::{Repeat, Schedule},
    };

    use super::*;

    const DAY: Date = date(2027, 1, 5);
    const DAY_BEFORE: DateTime = date(2027, 1, 4).at(12, 0, 0, 0);

    fn agenda(hours: &[i8]) -> Agenda {
        let mut agenda = Agenda::default();
        for hour in hours {
            let schedule = Schedule {
                end: None,
                date: DAY,
                time: Some(Time::constant(*hour, 0, 0, 0)),
                repeat: Repeat::Never,
            };
            agenda.add("entry".to_owned(), schedule, Kind::Event);
        }
        agenda
    }

    fn line(hours: &[i8], now: DateTime) -> Option<String> {
        describe_day(&agenda(hours).free_on(DAY, now), DAY, now)
    }

    #[test]
    fn a_day_is_told_in_one_line() {
        assert_eq!(line(&[], DAY_BEFORE).as_deref(), Some("Free all day"));
        assert_eq!(
            line(&[], DAY.at(15, 30, 0, 0)).as_deref(),
            Some("Free for the rest of the day")
        );
        assert_eq!(
            line(&[10, 14, 18], DAY_BEFORE).as_deref(),
            Some("11 h free: 08:00 to 10:00, 11:00 to 14:00 and 2 more")
        );
        assert_eq!(
            line(&[21], DAY.at(21, 5, 0, 0)).as_deref(),
            Some("No free time")
        );
        assert_eq!(line(&[], DAY.at(22, 0, 0, 0)), None);
        assert_eq!(line(&[], date(2027, 1, 6).at(9, 0, 0, 0)), None);
    }

    #[test]
    fn the_current_gap_says_when_it_ends() {
        let now = DAY.at(13, 15, 0, 0);
        let gaps = agenda(&[15]).free_on(DAY, now);
        let marks: Vec<String> = gaps
            .iter()
            .map(|gap| describe_gap(*gap, DAY, now))
            .collect();
        assert_eq!(marks, ["Free until 15:00", "6 h free"]);
    }

    #[test]
    fn the_next_free_time_is_now_or_later() {
        let next = |hour| describe_next(&agenda(&[15]), DAY.at(hour, 30, 0, 0));
        assert_eq!(next(13).as_deref(), Some("Free until 15:00"));
        assert_eq!(next(15).as_deref(), Some("Next free time: 16:00 to 22:00"));
        assert_eq!(next(22), None);
    }

    #[test]
    fn lengths_have_no_useless_part() {
        let lengths = [45, 120, 95].map(describe_length);
        assert_eq!(lengths, ["45 min", "2 h", "1 h 35 min"]);
    }
}
