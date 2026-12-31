//! Reading of folders and choice of free names.

use std::fs::{self, DirEntry};
use std::io::ErrorKind;
use std::path::Path;

use crate::file_name::FileName;
use crate::store::StoreError;

/// What a folder holds; nothing when it does not exist.
pub(super) fn folder_entries(folder: &Path) -> Result<Vec<DirEntry>, StoreError> {
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .collect::<Result<_, _>>()
            .map_err(|source| StoreError::read(folder, source)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(StoreError::read(folder, error)),
    }
}

/// `name`, or the first of `name 2`, `name 3`… that is not taken.
pub(super) fn first_free(name: FileName, is_taken: impl Fn(&FileName) -> bool) -> FileName {
    if !is_taken(&name) {
        return name;
    }
    let mut number = 2_u64;
    loop {
        let numbered = name.with_suffix(number);
        if !is_taken(&numbered) {
            return numbered;
        }
        number += 1;
    }
}
