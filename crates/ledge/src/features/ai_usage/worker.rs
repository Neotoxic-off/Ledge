//! Reads the session files of Claude Code, and keeps only numbers.

use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

use jiff::{Timestamp, ToSpan, ZonedDateTime};
use ledge_core::ai_usage::{ProjectNumber, Usage, UsageCounter};

use crate::worker::{Reporter, Wake, wait};

const SESSION_EXTENSION: &str = "jsonl";
/// Sessions of helpers are two folders below their project.
const MAX_DEPTH: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub today: Usage,
    /// Today and the six days before.
    pub week: Usage,
}

/// `None` when Claude Code left no files on this PC, or when they cannot be read.
pub type Reading = Option<Report>;

// shortcut: the files of the week are read whole each time, keep positions if that takes over a second.
pub fn run(requests: &Receiver<()>, reporter: &Reporter<Reading>) {
    while let Wake::Request(()) = wait(requests, None) {
        let reading = read().unwrap_or_else(|error| {
            eprintln!("ledge: cannot read the usage of Claude Code: {error}");
            None
        });
        if !reporter.report(reading) {
            return;
        }
    }
}

fn read() -> io::Result<Reading> {
    let Some(folder) = projects_folder().filter(|folder| folder.is_dir()) else {
        return Ok(None);
    };
    let midnight = ZonedDateTime::now()
        .start_of_day()
        .map_err(io::Error::other)?;
    let week = midnight
        .checked_sub(6.days())
        .map_err(io::Error::other)?
        .timestamp();
    let mut counter = UsageCounter::new(week);
    for (number, project) in fs::read_dir(folder)?.enumerate() {
        read_folder(
            &project?.path(),
            &mut counter,
            (ProjectNumber(number), week),
            MAX_DEPTH,
        );
    }
    Ok(Some(Report {
        today: counter.usage_since(midnight.timestamp()),
        week: counter.usage_since(week),
    }))
}

fn projects_folder() -> Option<PathBuf> {
    let settings = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let folder = settings.or_else(|| {
        let home = env::var_os("USERPROFILE")?;
        Some(Path::new(&home).join(".claude"))
    })?;
    Some(folder.join("projects"))
}

/// Reads the sessions of a project changed since a moment. One that cannot be read is skipped.
fn read_folder(
    folder: &Path,
    counter: &mut UsageCounter,
    (project, since): (ProjectNumber, Timestamp),
    depth: usize,
) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        let path = entry.path();
        let Ok(details) = entry.metadata() else {
            continue;
        };
        if details.is_dir() && depth > 0 {
            read_folder(&path, counter, (project, since), depth - 1);
            continue;
        }
        let is_session = path
            .extension()
            .is_some_and(|extension| extension == SESSION_EXTENSION);
        let is_recent = details
            .modified()
            .is_ok_and(|time| Timestamp::try_from(time).is_ok_and(|time| time >= since));
        if is_session && is_recent && read_session(&path, counter, project).is_err() {
            eprintln!("ledge: a session file of Claude Code cannot be read");
        }
    }
}

fn read_session(path: &Path, counter: &mut UsageCounter, project: ProjectNumber) -> io::Result<()> {
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        counter.add_line(&line?, project);
    }
    Ok(())
}
