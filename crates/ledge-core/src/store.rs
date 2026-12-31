//! Files written atomically: a crash leaves the old content or the new one, never half of it.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

/// What went wrong with a file, and which one.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("{} is not valid: {source}", path.display())]
    Format {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl StoreError {
    pub(crate) fn read(path: &Path, source: io::Error) -> Self {
        Self::Read {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn write(path: &Path, source: io::Error) -> Self {
        Self::Write {
            path: path.to_owned(),
            source,
        }
    }

    fn format(path: &Path, source: serde_json::Error) -> Self {
        Self::Format {
            path: path.to_owned(),
            source,
        }
    }
}

static TEMPORARY_FILES: AtomicU32 = AtomicU32::new(0);

/// Replaces the content of `path`, creating its folder when needed.
///
/// # Errors
/// `StoreError::Write` when the folder or the file cannot be written; the old content is then intact.
pub fn write_atomic(path: &Path, content: &[u8]) -> Result<(), StoreError> {
    let unique = TEMPORARY_FILES.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or("file");
    let temporary = path.with_file_name(format!(".{name}.{}-{unique}.tmp", std::process::id()));
    let result = write_then_rename(path, &temporary, content);
    if result.is_err() && temporary.exists() {
        fs::remove_file(&temporary).map_err(|source| StoreError::write(&temporary, source))?;
    }
    result.map_err(|source| StoreError::write(path, source))
}

fn write_then_rename(path: &Path, temporary: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create_new(temporary)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)
}

/// Reads a UTF-8 file; `None` when it does not exist.
///
/// # Errors
/// `StoreError::Read` when the file exists and cannot be read as text.
pub fn read_text(path: &Path) -> Result<Option<String>, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(StoreError::read(path, error)),
    }
}

/// Loads an agenda, spaces, a session or any other serialisable value; `None` when the file does not exist.
///
/// # Errors
/// `StoreError::Read` or `StoreError::Format`. The caller must not save over a file that failed to load
/// before calling [`back_up`].
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    read_text(path)?
        .map(|text| serde_json::from_str(&text).map_err(|source| StoreError::format(path, source)))
        .transpose()
}

/// Saves a value as readable JSON, atomically.
///
/// # Errors
/// `StoreError::Format` when the value cannot be written as JSON, `StoreError::Write` when the file cannot be written.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let text =
        serde_json::to_string_pretty(value).map_err(|source| StoreError::format(path, source))?;
    write_atomic(path, text.as_bytes())
}

/// Loads a value like [`load_json`], but sets an invalid file aside with [`back_up`] and starts again
/// without it. The caller may then save over it.
///
/// # Errors
/// `StoreError::Read` when the file cannot be read, `StoreError::Write` when it cannot be set aside.
pub fn load_or_back_up<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    match load_json(path) {
        Err(StoreError::Format { .. }) => back_up(path).map(|_| None),
        loaded => loaded,
    }
}

/// Copies `path` next to itself as `name.backup-N`, reusing an identical backup, and returns the copy.
///
/// # Errors
/// `StoreError::Read` or `StoreError::Write` when the copy cannot be made.
pub fn back_up(path: &Path) -> Result<PathBuf, StoreError> {
    let content = fs::read(path).map_err(|source| StoreError::read(path, source))?;
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or("file");
    let mut number = 1_u32;
    loop {
        let copy = path.with_file_name(format!("{name}.backup-{number}"));
        if !copy.exists() {
            write_atomic(&copy, &content)?;
            return Ok(copy);
        }
        if fs::read(&copy).map_err(|source| StoreError::read(&copy, source))? == content {
            return Ok(copy);
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempFolder, TestResult};

    #[test]
    fn write_atomic_replaces_content_and_leaves_no_temporary_file() -> TestResult {
        let folder = TempFolder::new()?;
        let path = folder.path().join("deep/value.json");
        save_json(&path, &vec![1, 2])?;
        save_json(&path, &vec![3])?;
        assert_eq!(load_json::<Vec<i32>>(&path)?, Some(vec![3]));
        assert_eq!(fs::read_dir(folder.path().join("deep"))?.count(), 1);
        Ok(())
    }

    #[test]
    fn write_atomic_to_a_folder_reports_an_error_and_cleans_up() -> TestResult {
        let folder = TempFolder::new()?;
        let path = folder.path().join("taken");
        fs::create_dir_all(path.join("child"))?;
        assert!(matches!(
            write_atomic(&path, b"x"),
            Err(StoreError::Write { .. })
        ));
        assert_eq!(fs::read_dir(folder.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn load_json_distinguishes_missing_invalid_and_unreadable() -> TestResult {
        let folder = TempFolder::new()?;
        let path = folder.path().join("value.json");
        assert_eq!(load_json::<u8>(&path)?, None);
        fs::write(&path, "{")?;
        assert!(matches!(
            load_json::<u8>(&path),
            Err(StoreError::Format { .. })
        ));
        fs::write(&path, [0xFF, 0xFE])?;
        assert!(matches!(
            load_json::<u8>(&path),
            Err(StoreError::Read { .. })
        ));
        Ok(())
    }

    #[test]
    fn an_invalid_file_is_set_aside() -> TestResult {
        let folder = TempFolder::new()?;
        let path = folder.path().join("value.json");
        assert_eq!(load_or_back_up::<u8>(&path)?, None);
        fs::write(&path, "7")?;
        assert_eq!(load_or_back_up::<u8>(&path)?, Some(7));
        fs::write(&path, "{")?;
        assert_eq!(load_or_back_up::<u8>(&path)?, None);
        let copy = folder.path().join("value.json.backup-1");
        assert_eq!(fs::read_to_string(copy)?, "{");
        Ok(())
    }

    #[test]
    fn back_up_keeps_each_distinct_content_once() -> TestResult {
        let folder = TempFolder::new()?;
        let path = folder.path().join("a.json");
        fs::write(&path, "one")?;
        let first = back_up(&path)?;
        assert_eq!(back_up(&path)?, first);
        fs::write(&path, "two")?;
        let second = back_up(&path)?;
        assert_eq!(fs::read_to_string(first)?, "one");
        assert_eq!(fs::read_to_string(second)?, "two");
        Ok(())
    }
}
