//! The pill that says hello while nothing else happens.

use jiff::civil::Time;

use super::live::{LivePill, Picture};
use crate::features::PanelKind;

const SUN: char = '\u{E706}';
const MOON: char = '\u{E708}';
const WIDTH: f32 = 172.0;

/// What to say at this time.
pub fn greeting_at(time: Time) -> &'static str {
    words_at(time).1
}

/// A click opens the day of the user.
pub fn pill(time: Time) -> LivePill {
    let (picture, title) = words_at(time);
    LivePill {
        panel: PanelKind::YourDay,
        subject: "Your day",
        picture: Picture::Glyph(picture),
        title: title.to_owned(),
        progress: None,
        width: WIDTH,
    }
}

fn words_at(time: Time) -> (char, &'static str) {
    match time.hour() {
        5..12 => (SUN, "Good morning"),
        12..18 => (SUN, "Good afternoon"),
        18..22 => (MOON, "Good evening"),
        _ => (MOON, "Good night"),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;

    use super::*;

    #[test]
    fn words_follow_the_hour() {
        let said = |hour| words_at(time(hour, 0, 0, 0)).1;
        let expected = [
            (0, "Good night"),
            (4, "Good night"),
            (5, "Good morning"),
            (12, "Good afternoon"),
            (18, "Good evening"),
            (22, "Good night"),
        ];
        for (hour, words) in expected {
            assert_eq!(said(hour), words, "{hour}");
        }
    }
}
