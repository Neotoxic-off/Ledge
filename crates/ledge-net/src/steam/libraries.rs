//! The folders where Steam installs games, one per drive the user chose.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::manifest::{Token, next_token};

const MAX_LIST_BYTES: u64 = 1024 * 1024;
const APPS_FOLDER: &str = "steamapps";

/// The `steamapps` folders of a Steam installation, for [`super::SteamDownloads::new`].
///
/// # Errors
/// When the list of libraries exists and cannot be read.
pub fn library_folders(steam: &Path) -> io::Result<Vec<PathBuf>> {
    let own = steam.join(APPS_FOLDER);
    let file = match File::open(own.join("libraryfolders.vdf")) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(existing(vec![own])),
        file => file?,
    };
    let mut content = Vec::new();
    file.take(MAX_LIST_BYTES).read_to_end(&mut content)?;
    let libraries = library_paths(&String::from_utf8_lossy(&content));
    let folders = libraries
        .iter()
        .map(|path| Path::new(path).join(APPS_FOLDER));
    Ok(existing(folders.collect()))
}

/// A library on a drive that is not plugged in is skipped.
fn existing(mut folders: Vec<PathBuf>) -> Vec<PathBuf> {
    folders.retain(|folder| folder.is_dir());
    folders
}

fn library_paths(input: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut pending_key: Option<String> = None;
    let mut characters = input.chars();
    while let Some(token) = next_token(&mut characters) {
        match (token, pending_key.take()) {
            (Token::Text(value), Some(key)) if key.eq_ignore_ascii_case("path") => {
                paths.push(value);
            }
            (Token::Text(key), None) => pending_key = Some(key),
            _ => {}
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_library_is_found() {
        let list = r#""libraryfolders"
{
    "0" { "path" "C:\\Program Files (x86)\\Steam" "label" "" "apps" { "228980" "1" } }
    "1" { "path" "D:\\Games" "label" "path" }
}"#;
        assert_eq!(
            library_paths(list),
            [r"C:\Program Files (x86)\Steam", r"D:\Games"]
        );
        assert_eq!(library_paths("\"path"), [""; 0]);
    }

    #[test]
    fn a_folder_without_steam_has_no_library() -> io::Result<()> {
        let folders = library_folders(Path::new(r"C:\Ledge.Test\missing"))?;
        assert_eq!(folders, Vec::<PathBuf>::new());
        Ok(())
    }
}
