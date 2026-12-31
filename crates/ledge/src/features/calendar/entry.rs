//! What one typed line means: an event, something to do, an alarm, a bill or a subscription.

use jiff::civil::{Date, DateTime};
use ledge_core::{
    agenda::{Currency, Kind, Money},
    schedule::{Repeat, Schedule, Weekdays},
    when::{EntryKind, WhenError, parse},
};

const SYMBOLS: [(char, &str); 3] = [('€', "EUR"), ('$', "USD"), ('£', "GBP")];
const CODES: [&str; 7] = ["EUR", "USD", "GBP", "CHF", "CAD", "AUD", "JPY"];
const WEEKDAY_NAMES: [(jiff::civil::Weekday, &str); 7] = [
    (jiff::civil::Weekday::Monday, "Mon"),
    (jiff::civil::Weekday::Tuesday, "Tue"),
    (jiff::civil::Weekday::Wednesday, "Wed"),
    (jiff::civil::Weekday::Thursday, "Thu"),
    (jiff::civil::Weekday::Friday, "Fri"),
    (jiff::civil::Weekday::Saturday, "Sat"),
    (jiff::civil::Weekday::Sunday, "Sun"),
];

/// Something understood but not added yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub schedule: Schedule,
    pub kind: Kind,
}

/// The kind that the first word asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Anything,
    Task,
    Bill,
    Subscription,
}

impl Wanted {
    fn from_word(word: &str) -> Self {
        match word.to_lowercase().trim_end_matches(':') {
            "todo" | "task" => Self::Task,
            "bill" => Self::Bill,
            "subscription" => Self::Subscription,
            _ => Self::Anything,
        }
    }
}

/// Understands a line. Without a date, it is something to do on the day on display.
///
/// # Errors
/// A [`WhenError`] that can be shown as it is.
pub fn understand(text: &str, now: DateTime, shown_day: Date) -> Result<Draft, WhenError> {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let wanted = words
        .first()
        .map_or(Wanted::Anything, |word| Wanted::from_word(word));
    if wanted != Wanted::Anything {
        words.remove(0);
    }
    let price = take_price(&mut words);
    let line = words.join(" ");
    let (entry, has_date) = match parse(&line, now) {
        Err(WhenError::NoDate) => {
            let dated = format!("{line} {}", shown_day.strftime("%d/%m/%Y"));
            (parse(&dated, now)?, false)
        }
        understood => (understood?, true),
    };
    let repeats = entry.schedule.repeat != Repeat::Never;
    let kind = match (price, entry.kind) {
        (Some(price), _) if wanted == Wanted::Bill => Kind::Bill(price),
        (Some(price), _) if repeats || wanted == Wanted::Subscription => Kind::Subscription(price),
        (Some(price), _) => Kind::Bill(price),
        (None, EntryKind::Alarm) if entry.schedule.time.is_none() => return Err(WhenError::NoDate),
        (None, EntryKind::Alarm) => Kind::Alarm,
        (None, EntryKind::Reminder) => Kind::Reminder,
        (None, EntryKind::Event) if !has_date || wanted == Wanted::Task => Kind::Reminder,
        (None, EntryKind::Event) => Kind::Event,
    };
    let title = Some(entry.title)
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| kind_name(&kind, &entry.schedule).to_owned());
    let mut schedule = entry.schedule;
    schedule.end = schedule.end.filter(|_| kind.takes_time());
    Ok(Draft {
        title,
        schedule,
        kind,
    })
}

/// Takes `13.99€`, `$5` or `13.99 EUR` out of the words, so that it is not read as a date.
fn take_price(words: &mut Vec<&str>) -> Option<Money> {
    for index in 0..words.len() {
        if let Some(price) = price_with_symbol(words[index]) {
            words.remove(index);
            return Some(price);
        }
        let code = words.get(index + 1).filter(|code| CODES.contains(code));
        if let Some(price) = code.and_then(|code| money(words[index], code)) {
            words.drain(index..=index + 1);
            return Some(price);
        }
    }
    None
}

fn price_with_symbol(word: &str) -> Option<Money> {
    SYMBOLS.into_iter().find_map(|(symbol, code)| {
        let amount = word
            .strip_prefix(symbol)
            .or_else(|| word.strip_suffix(symbol))?;
        money(amount, code)
    })
}

fn money(amount: &str, code: &str) -> Option<Money> {
    Money::parse(amount, Currency::parse(code).ok()?).ok()
}

pub const fn kind_name(kind: &Kind, schedule: &Schedule) -> &'static str {
    match kind {
        Kind::Event => "Event",
        Kind::Reminder if schedule.time.is_none() => "To do",
        Kind::Reminder => "Reminder",
        Kind::Alarm => "Alarm",
        Kind::Bill(_) => "Bill",
        Kind::Subscription(_) => "Subscription",
    }
}

/// `15:00`, or `15:00 to 16:30`.
pub fn hours(schedule: &Schedule) -> Option<String> {
    let start = schedule.time?.strftime("%H:%M");
    Some(match schedule.end {
        Some(end) => format!("{start} to {}", end.strftime("%H:%M")),
        None => start.to_string(),
    })
}

/// `Event: Dentist, Fri 1 Jan 15:00, every week`.
pub fn describe(draft: &Draft) -> String {
    let schedule = &draft.schedule;
    let day = schedule.date.strftime("%a %-d %b").to_string();
    let when = match hours(schedule) {
        Some(hours) => format!("{day} {hours}"),
        None => day,
    };
    let price = draft.kind.price().map(ToString::to_string);
    let parts: Vec<String> = [Some(when), price, describe_repeat(schedule.repeat)]
        .into_iter()
        .flatten()
        .collect();
    let kind = kind_name(&draft.kind, schedule);
    format!("{kind}: {}, {}", draft.title, parts.join(", "))
}

/// `every 2 weeks on Mon, Wed`; `None` for something that happens once.
pub fn describe_repeat(repeat: Repeat) -> Option<String> {
    let each = |every: u16, unit: &str| {
        if every == 1 {
            format!("every {unit}")
        } else {
            format!("every {every} {unit}s")
        }
    };
    Some(match repeat {
        Repeat::Never => return None,
        Repeat::Daily { every } => each(every.get(), "day"),
        Repeat::Weekly { every, days } => match (every.get(), days) {
            (1, Weekdays::EVERY_DAY) => "every day".to_owned(),
            (1, Weekdays::WORKDAYS) => "weekdays".to_owned(),
            (1, Weekdays::WEEKEND) => "weekends".to_owned(),
            (count, _) => format!("{} on {}", each(count, "week"), names_of(days)),
        },
        Repeat::Monthly { every, day } => format!("{} on day {day}", each(every.get(), "month")),
        Repeat::Yearly { every } => each(every.get(), "year"),
    })
}

fn names_of(days: Weekdays) -> String {
    let names: Vec<&str> = WEEKDAY_NAMES
        .iter()
        .filter(|(day, _)| days.contains(*day))
        .map(|(_, name)| *name)
        .collect();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn understood(text: &str) -> Result<String, WhenError> {
        let now = date(2026, 12, 30).at(10, 0, 0, 0);
        understand(text, now, date(2027, 1, 5)).map(|draft| describe(&draft))
    }

    #[test]
    fn a_line_says_what_it_adds() -> Result<(), WhenError> {
        let cases = [
            ("Dentist tomorrow 15:00", "Event: Dentist, Thu 31 Dec 15:00"),
            (
                "remind me to call at 18:00",
                "Reminder: call, Wed 30 Dec 18:00",
            ),
            ("Buy milk", "To do: Buy milk, Tue 5 Jan"),
            ("todo taxes tomorrow", "To do: taxes, Thu 31 Dec"),
            (
                "alarm 7:30 weekdays",
                "Alarm: Alarm, Thu 31 Dec 07:30, weekdays",
            ),
            (
                "Music 13.99€ every month on the 1st",
                "Subscription: Music, Fri 1 Jan, €13.99, every month on day 1",
            ),
            (
                "bill Rent 800 EUR every month on the 1st",
                "Bill: Rent, Fri 1 Jan, €800.00, every month on day 1",
            ),
            ("Plumber $90 tomorrow", "Bill: Plumber, Thu 31 Dec, $90.00"),
        ];
        for (text, expected) in cases {
            assert_eq!(understood(text)?, expected, "{text}");
        }
        Ok(())
    }

    #[test]
    fn an_empty_line_and_an_alarm_without_a_time_are_refused() {
        assert_eq!(understood(" "), Err(WhenError::Empty));
        assert_eq!(understood("alarm"), Err(WhenError::NoDate));
    }
}
