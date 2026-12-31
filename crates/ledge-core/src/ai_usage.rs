//! How much Claude Code was used, from the lines of its local session files.
//!
//! Only times, identifiers and token counts are read out of a line. What was written in the session is skipped by the
//! parser and never stored.

use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_written: u64,
}

/// The use of a period.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub tokens: Tokens,
    pub sessions: usize,
    pub projects: usize,
}

/// Tells the projects apart without keeping their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProjectNumber(pub usize);

struct Message {
    at: Timestamp,
    session: String,
    project: ProjectNumber,
    tokens: Tokens,
}

/// Collects the messages sent since a moment.
pub struct UsageCounter {
    since: Timestamp,
    /// By identifier: a message is written several times while its answer grows, and copied into resumed sessions.
    messages: HashMap<String, Message>,
}

impl UsageCounter {
    #[must_use]
    pub fn new(since: Timestamp) -> Self {
        Self {
            since,
            messages: HashMap::new(),
        }
    }

    /// Reads one line. A line of another kind, or in a format that is not known, is skipped.
    pub fn add_line(&mut self, line: &[u8], project: ProjectNumber) {
        let Ok(line) = serde_json::from_slice::<Line>(line) else {
            return;
        };
        if line.timestamp < self.since {
            return;
        }
        let usage = line.message.usage;
        let tokens = Tokens {
            input: usage.input,
            output: usage.output,
            cache_read: usage.cache_read,
            cache_written: usage.cache_written,
        };
        let message = Message {
            at: line.timestamp,
            session: line.session,
            project,
            tokens,
        };
        self.messages.insert(line.message.id, message);
    }

    /// The use since a moment, which cannot be earlier than the one given to [`UsageCounter::new`].
    #[must_use]
    pub fn usage_since(&self, start: Timestamp) -> Usage {
        let recent = || self.messages.values().filter(|message| message.at >= start);
        let sessions: HashSet<&str> = recent().map(|message| message.session.as_str()).collect();
        let projects: HashSet<ProjectNumber> = recent().map(|message| message.project).collect();
        Usage {
            tokens: recent().fold(Tokens::default(), |total, message| {
                total.plus(message.tokens)
            }),
            sessions: sessions.len(),
            projects: projects.len(),
        }
    }
}

impl Tokens {
    fn plus(self, other: Self) -> Self {
        Self {
            input: self.input.saturating_add(other.input),
            output: self.output.saturating_add(other.output),
            cache_read: self.cache_read.saturating_add(other.cache_read),
            cache_written: self.cache_written.saturating_add(other.cache_written),
        }
    }
}

#[derive(Deserialize)]
struct Line {
    timestamp: Timestamp,
    #[serde(rename = "sessionId")]
    session: String,
    message: LineMessage,
}

#[derive(Deserialize)]
struct LineMessage {
    id: String,
    usage: LineUsage,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LineUsage {
    #[serde(rename = "input_tokens")]
    input: u64,
    #[serde(rename = "output_tokens")]
    output: u64,
    #[serde(rename = "cache_read_input_tokens")]
    cache_read: u64,
    #[serde(rename = "cache_creation_input_tokens")]
    cache_written: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, session: &str, time: &str, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{time}","sessionId":"{session}","message":{{"id":"{id}",
            "content":[{{"type":"text","text":"secret"}}],"usage":{{"input_tokens":2,"output_tokens":{output},
            "new_field":{{"a":1}}}}}}}}"#
        )
    }

    #[test]
    fn a_message_written_twice_counts_once() -> Result<(), jiff::Error> {
        let week = "2026-12-25T00:00:00Z".parse()?;
        let today = "2026-12-31T00:00:00Z".parse()?;
        let mut counter = UsageCounter::new(week);
        let lines = [
            (line("a", "s1", "2026-12-31T10:00:00Z", 5), 0),
            (line("a", "s1", "2026-12-31T10:00:01Z", 9), 0),
            (line("b", "s2", "2026-12-26T10:00:00Z", 1), 1),
            (line("c", "s3", "2026-12-01T10:00:00Z", 100), 2),
        ];
        for (text, project) in &lines {
            counter.add_line(text.as_bytes(), ProjectNumber(*project));
        }
        let day = counter.usage_since(today);
        assert_eq!((day.tokens.input, day.tokens.output), (2, 9));
        assert_eq!((day.sessions, day.projects), (1, 1));
        let seven_days = counter.usage_since(week);
        assert_eq!((seven_days.tokens.input, seven_days.tokens.output), (4, 10));
        assert_eq!((seven_days.sessions, seven_days.projects), (2, 2));
        Ok(())
    }

    #[test]
    fn unknown_lines_are_skipped() {
        let mut counter = UsageCounter::new(Timestamp::UNIX_EPOCH);
        let lines: [&[u8]; 5] = [
            b"",
            b"{",
            b"{\"type\":\"user\"}",
            b"\xff\xfe",
            br#"{"timestamp":1,"sessionId":"s","message":{"id":"a","usage":{"output_tokens":"many"}}}"#,
        ];
        for text in lines {
            counter.add_line(text, ProjectNumber(0));
        }
        assert_eq!(counter.usage_since(Timestamp::UNIX_EPOCH), Usage::default());
    }
}
