//! What Ledge changes in Windows, saved on disk before the change so that it can be given back.

use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::Path,
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{Error, Result};

/// `None` when nothing is to be given back. A damaged journal gives the default: a usual Windows is
/// better than none.
pub(crate) fn read<T: Default + DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(source) if source.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(access_error(path, source)),
    };
    // A power cut can damage the file.
    Ok(Some(serde_json::from_slice(&text).unwrap_or_else(
        |error| {
            eprintln!("ledge: {} is damaged: {error}", path.display());
            T::default()
        },
    )))
}

pub(crate) fn write(path: &Path, state: &impl Serialize) -> Result<()> {
    let text = serde_json::to_vec(state).map_err(|source| Error::JournalFormat {
        path: path.to_owned(),
        source,
    })?;
    // Rename is atomic: a crash never leaves half a journal.
    let partial = path.with_extension("part");
    File::create(&partial)
        .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&partial, path))
        .map_err(|source| access_error(path, source))
}

/// Does nothing when there is no journal.
pub(crate) fn delete(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(source) if source.kind() != ErrorKind::NotFound => Err(access_error(path, source)),
        _ => Ok(()),
    }
}

fn access_error(path: &Path, source: std::io::Error) -> Error {
    Error::Journal {
        path: path.to_owned(),
        source,
    }
}
