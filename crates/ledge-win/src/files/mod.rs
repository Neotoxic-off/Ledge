//! Finds the user's files and the pages of Windows Settings.

mod index;
mod known;
mod scan;
mod settings_pages;

use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use windows::{
    Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, KF_FLAG_DEFAULT,
        SHGetKnownFolderPath,
    },
    core::GUID,
};

pub use known::{downloads_folder, free_space, steam_folder};
pub use settings_pages::{SETTINGS_PAGES, SettingsPage};

use crate::{Result, interop::take_string};

/// How long the scan of the user's folders may last.
const SCAN_TIME: Duration = Duration::from_millis(800);
const MAX_WORDS: usize = 8;
const MAX_WORD_LENGTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    File,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    pub path: PathBuf,
    pub kind: FileKind,
}

/// Finds at most `max_results` files whose name contains every word of `query`, through the index
/// of Windows. Without an answer from it, the desktop, documents and downloads are scanned for a
/// short time. Call it from a worker thread.
#[must_use]
pub fn search(query: &str, max_results: usize) -> Vec<FoundFile> {
    let words = split_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let indexed = index::search(&words, max_results).unwrap_or_else(|error| {
        eprintln!("ledge: the index of Windows did not answer: {error}");
        Vec::new()
    });
    // The index still lists files deleted a moment ago.
    let found: Vec<FoundFile> = indexed.into_iter().filter_map(describe).collect();
    if !found.is_empty() {
        return found;
    }
    let deadline = Instant::now() + SCAN_TIME;
    scan::search(user_folders(), &words, max_results, deadline)
}

/// Lowercase words made of letters and digits only: nothing in them can alter a query.
fn split_words(query: &str) -> Vec<String> {
    query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        .map(|word| word.to_lowercase().chars().take(MAX_WORD_LENGTH).collect())
        .collect()
}

fn describe(path: PathBuf) -> Option<FoundFile> {
    let kind = if fs::metadata(&path).ok()?.is_dir() {
        FileKind::Folder
    } else {
        FileKind::File
    };
    Some(FoundFile { path, kind })
}

fn user_folders() -> Vec<PathBuf> {
    [FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads]
        .iter()
        .filter_map(|folder| known_folder(folder).ok())
        .collect()
}

pub(crate) fn known_folder(folder: &GUID) -> Result<PathBuf> {
    // SAFETY: the id outlives the call; the returned string is freed by `take_string`.
    let path = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }?;
    Ok(PathBuf::from(take_string(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_is_reduced_to_plain_words() {
        assert_eq!(
            split_words("Rapport_2024 'x' \"*\" ÉTÉ.pdf"),
            ["rapport", "2024", "x", "été", "pdf"]
        );
        assert_eq!(split_words(" .*'\" "), Vec::<String>::new());
        assert_eq!(split_words(&"a ".repeat(20)).len(), MAX_WORDS);
        assert_eq!(split_words(&"a".repeat(100)), ["a".repeat(MAX_WORD_LENGTH)]);
    }

    #[test]
    fn user_folders_exist() {
        let folders = user_folders();
        assert_eq!(folders.len(), 3);
        assert!(folders.iter().all(|folder| folder.is_dir()));
    }

    #[test]
    fn empty_query_and_unknown_name_find_nothing() {
        assert_eq!(search("  ", 5), []);
        let start = Instant::now();
        assert_eq!(search("zqxjledgemissing7731", 5), []);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
