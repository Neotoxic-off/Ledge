//! Fetches the gallery and reads the picture of the user.

use std::{path::PathBuf, sync::mpsc::Receiver};

use ledge_core::style::{GalleryStyle, read_gallery};
use ledge_win::{apps::Icon, file_dialog, picture};

use crate::{features::updates::repository_client, worker::Reporter};

const GALLERY_FILE: &str = "gallery/styles.json";
/// In pixels. The panel hides most of the picture, so a finer one would not look better.
const PICTURE_EDGE: u32 = 512;

pub enum Request {
    Gallery,
    /// Lets the user choose a picture.
    Choose,
    Read(PathBuf),
}

pub enum Update {
    /// `None` when the gallery cannot be read.
    Gallery(Option<Vec<GalleryStyle>>),
    Chosen(PathBuf),
    /// `None` when the picture cannot be read.
    Picture(PathBuf, Option<Icon>),
}

// shortcut: the gallery and the pictures wait while the file dialog is open, extend with a thread for the dialog when
// that is seen.
pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    for request in requests {
        let update = match request {
            Request::Gallery => Some(Update::Gallery(fetch())),
            Request::Choose => choose().map(Update::Chosen),
            Request::Read(path) => {
                let picture = read(&path);
                Some(Update::Picture(path, picture))
            }
        };
        if update.is_some_and(|update| !reporter.report(update)) {
            return;
        }
    }
}

fn fetch() -> Option<Vec<GalleryStyle>> {
    let content = repository_client().and_then(|client| client.read_file(GALLERY_FILE));
    let content = content
        .inspect_err(|error| eprintln!("ledge: cannot read the gallery: {error}"))
        .ok()?;
    read_gallery(&content)
        .inspect_err(|error| eprintln!("ledge: the gallery is damaged: {error}"))
        .ok()
}

fn choose() -> Option<PathBuf> {
    file_dialog::pick_file("Choose a picture")
        .inspect_err(|error| eprintln!("ledge: cannot choose a picture: {error}"))
        .ok()?
}

fn read(path: &std::path::Path) -> Option<Icon> {
    picture::read_square(path, PICTURE_EDGE)
        .inspect_err(|error| eprintln!("ledge: cannot read the picture: {error}"))
        .ok()
}
