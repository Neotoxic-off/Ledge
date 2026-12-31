//! Measures how much a download has written.

use std::{fs, io, path::Path};

use crate::Bytes;

/// shortcut: the size stops growing past this many files, raise it if a game ever ships more.
const MAX_ENTRIES: usize = 200_000;

/// The size of every file below `folder`, zero when the folder does not exist. Links are not followed.
pub(super) fn folder_size(folder: &Path) -> io::Result<Bytes> {
    let mut pending = vec![folder.to_owned()];
    let mut size = 0_u64;
    let mut seen = 0_usize;
    while let Some(directory) = pending.pop()
        && seen < MAX_ENTRIES
    {
        for entry in entries(&directory)? {
            seen += 1;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                size = size.saturating_add(entry.metadata()?.len());
            }
        }
    }
    Ok(Bytes(size))
}

/// Nothing for a missing folder: Steam creates and removes it at any time.
fn entries(directory: &Path) -> io::Result<Vec<fs::DirEntry>> {
    match fs::read_dir(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        entries => entries?.take(MAX_ENTRIES).collect(),
    }
}
