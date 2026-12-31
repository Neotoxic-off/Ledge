//! Names of days, months and small numbers.

use jiff::civil::Weekday;

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const SHORT_LENGTH: usize = 3;
const NUMBERS: [&str; 10] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];
const MAX_COUNT: u64 = 100_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    Full,
    /// `sun` and `sat` are also ordinary words.
    Short,
}

pub(super) fn weekday(name: &str) -> Option<(Weekday, Form)> {
    let day = match name {
        "monday" | "mon" => Weekday::Monday,
        "tuesday" | "tue" | "tues" => Weekday::Tuesday,
        "wednesday" | "wed" => Weekday::Wednesday,
        "thursday" | "thu" | "thur" | "thurs" => Weekday::Thursday,
        "friday" | "fri" => Weekday::Friday,
        "saturday" | "sat" => Weekday::Saturday,
        "sunday" | "sun" => Weekday::Sunday,
        _ => return None,
    };
    let form = if name.ends_with("day") {
        Form::Full
    } else {
        Form::Short
    };
    Some((day, form))
}

/// The number of a month, from 1.
pub(super) fn month(name: &str) -> Option<i8> {
    let is_name = |full: &&str| *full == name || full[..SHORT_LENGTH] == *name;
    let index = MONTHS.iter().position(is_name)?;
    i8::try_from(index + 1).ok()
}

/// A number in digits or in words.
pub(super) fn count(word: &str) -> Option<u64> {
    if matches!(word, "a" | "an") {
        return Some(1);
    }
    if let Some(index) = NUMBERS.iter().position(|name| *name == word) {
        return u64::try_from(index + 1).ok();
    }
    word.parse().ok().filter(|count| *count <= MAX_COUNT)
}
