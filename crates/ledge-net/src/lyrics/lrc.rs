//! The LRC format: lines that start with `[mm:ss.xx]`.

use std::time::Duration;

use super::{LyricLine, SyncedLyrics};
use crate::PlainText;

const MAX_LINES: usize = 5_000;
const SECONDS_PER_MINUTE: u64 = 60;
const MILLISECONDS_PER_SECOND: u64 = 1_000;
const MILLISECOND_DIGITS: usize = 3;

enum Tag {
    Start(Duration),
    /// Milliseconds. A positive offset shows the lyrics sooner.
    Offset(i64),
}

/// Lines without a valid timestamp are left out. `[offset:ms]` is applied to every line.
#[must_use]
pub fn parse_lrc(input: &str) -> SyncedLyrics {
    let mut offset = 0;
    let mut lines = Vec::new();
    for raw_line in input.lines() {
        let (tags, text) = split_tags(raw_line);
        let text = PlainText::line(text);
        for tag in tags {
            match tag {
                Tag::Start(start) => lines.push(LyricLine {
                    start,
                    text: text.clone(),
                }),
                Tag::Offset(milliseconds) => offset = milliseconds,
            }
        }
        if lines.len() >= MAX_LINES {
            break;
        }
    }
    lines.truncate(MAX_LINES);
    for line in &mut lines {
        line.start = shift(line.start, offset);
    }
    lines.sort_by_key(|line| line.start);
    SyncedLyrics { lines }
}

fn split_tags(line: &str) -> (Vec<Tag>, &str) {
    let mut tags = Vec::new();
    let mut rest = line.trim();
    while let Some((tag, after)) = split_tag(rest) {
        tags.push(tag);
        rest = after.trim_start();
    }
    (tags, rest)
}

fn split_tag(line: &str) -> Option<(Tag, &str)> {
    let (content, after) = line.strip_prefix('[')?.split_once(']')?;
    let tag = match content.strip_prefix("offset:") {
        Some(offset) => Tag::Offset(offset.trim().parse().ok()?),
        None => Tag::Start(parse_timestamp(content)?),
    };
    Some((tag, after))
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx`.
fn parse_timestamp(timestamp: &str) -> Option<Duration> {
    let (minutes, rest) = timestamp.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, "0"));
    if fraction.len() > MILLISECOND_DIGITS {
        return None;
    }
    let minutes = u64::from(parse_digits(minutes)?);
    let seconds = u64::from(parse_digits(seconds)?);
    let milliseconds = u64::from(parse_digits(&format!("{fraction:0<MILLISECOND_DIGITS$}"))?);
    (seconds < SECONDS_PER_MINUTE).then(|| {
        let whole_seconds = minutes * SECONDS_PER_MINUTE + seconds;
        Duration::from_millis(whole_seconds * MILLISECONDS_PER_SECOND + milliseconds)
    })
}

/// `str::parse` alone would accept a leading `+`.
fn parse_digits(digits: &str) -> Option<u32> {
    let has_only_digits = digits.bytes().all(|byte| byte.is_ascii_digit());
    has_only_digits.then(|| digits.parse().ok()).flatten()
}

fn shift(start: Duration, offset: i64) -> Duration {
    let distance = Duration::from_millis(offset.unsigned_abs());
    if offset > 0 {
        start.saturating_sub(distance)
    } else {
        start.saturating_add(distance)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use proptest::prelude::*;

    use super::parse_lrc;

    #[test]
    fn parse_lrc_reads_repeated_stamps_and_offset() {
        let input = "[ar:X]\n[offset:500]\n[00:10.5][00:01.250]a\nplain\n[1:75]bad\n[00:02]b";
        let lyrics = parse_lrc(input);
        let found: Vec<(u128, &str)> = lyrics
            .lines()
            .iter()
            .map(|line| (line.start.as_millis(), line.text.as_str()))
            .collect();
        assert_eq!(found, [(750, "a"), (1_500, "b"), (10_000, "a")]);
    }

    #[test]
    fn line_at_returns_the_current_line() {
        let lyrics = parse_lrc("[00:01]a\n[00:02]b");
        for (milliseconds, expected) in [
            (999, None),
            (1_000, Some("a")),
            (1_999, Some("a")),
            (60_000, Some("b")),
        ] {
            let line = lyrics.line_at(Duration::from_millis(milliseconds));
            assert_eq!(line.map(|line| line.text.as_str()), expected);
        }
    }

    proptest! {
        #[test]
        fn parse_lrc_never_panics(input in r"(\[(offset:)?[0-9:.\-a-z]{0,24}\]?|.|\n){0,40}") {
            let lyrics = parse_lrc(&input);
            prop_assert!(lyrics.lines().is_sorted_by_key(|line| line.start));
        }
    }
}
