//! Saves a file sent by a phone without trusting its name, its size or its content.

pub(crate) mod name;

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use name::SafeName;

const MAX_NUMBERED_NAMES: u32 = 10_000;
/// The Mark of the Web: `ZoneId=3` is the internet zone.
const MARK_OF_THE_WEB: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

/// Why a file was not sent or received.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum TransferFailure {
    #[error("the file name is not allowed")]
    ForbiddenName,
    #[error("the phone did not say how big the file is")]
    UnknownSize,
    #[error("the phone did not say where the file is")]
    Unreachable,
    #[error("there is not enough free space")]
    NoSpace,
    #[error("too many transfers at once")]
    TooManyTransfers,
    #[error("the transfer stopped after {received} of {expected} bytes")]
    Incomplete { received: u64, expected: u64 },
    #[error("only files can be sent")]
    NotAFile,
    #[error("the phone is not connected or not paired")]
    NotPaired,
    #[error("{0}")]
    Io(io::ErrorKind),
}

impl From<io::Error> for TransferFailure {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

/// Writes exactly `size` bytes of `source` under a free name in `folder`. Nothing is left behind on failure.
pub(crate) fn save(
    folder: &Path,
    name: &SafeName,
    size: u64,
    source: impl Read,
) -> Result<PathBuf, TransferFailure> {
    let (part_path, part) = create_free(folder, &format!("{}.part", name.as_str()))?;
    let saved =
        fill(&part_path, part, size, source).and_then(|()| publish(&part_path, folder, name));
    if saved.is_err() {
        // The first failure matters more than a leftover partial file.
        fs::remove_file(&part_path).ok();
    }
    saved
}

fn fill(path: &Path, mut part: File, size: u64, source: impl Read) -> Result<(), TransferFailure> {
    mark_from_internet(path)?;
    let received = io::copy(&mut source.take(size), &mut part)?;
    if received == size {
        Ok(())
    } else {
        Err(TransferFailure::Incomplete {
            received,
            expected: size,
        })
    }
}

fn mark_from_internet(path: &Path) -> io::Result<()> {
    let mut stream = OsString::from(path);
    stream.push(":Zone.Identifier");
    fs::write(stream, MARK_OF_THE_WEB)
}

/// Windows renames over an existing file, so the final name is first taken with an empty file of ours.
fn publish(part: &Path, folder: &Path, name: &SafeName) -> Result<PathBuf, TransferFailure> {
    let (path, placeholder) = create_free(folder, name.as_str())?;
    drop(placeholder);
    if let Err(error) = fs::rename(part, &path) {
        // The placeholder is empty and ours; the failure to report is the rename.
        fs::remove_file(&path).ok();
        return Err(error.into());
    }
    Ok(path)
}

/// Creates `name`, or `name (1)`, `name (2)`... when it exists.
fn create_free(folder: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    for number in 0..MAX_NUMBERED_NAMES {
        let path = folder.join(numbered(name, number));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn numbered(name: &str, number: u32) -> String {
    if number == 0 {
        return name.to_owned();
    }
    let extension_start = name.rfind('.').filter(|&dot| dot > 0).unwrap_or(name.len());
    let (stem, extension) = name.split_at(extension_start);
    format!("{stem} ({number}){extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_keeps_the_extension() {
        assert_eq!(numbered("a.tar.gz", 0), "a.tar.gz");
        assert_eq!(numbered("a.jpg", 2), "a (2).jpg");
        assert_eq!(numbered(".profile", 1), ".profile (1)");
        assert_eq!(numbered("README", 1), "README (1)");
    }
}
