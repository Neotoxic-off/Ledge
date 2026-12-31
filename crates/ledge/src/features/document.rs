//! A file of a feature: read when Ledge starts, saved in the background.

use std::{path::Path, sync::mpsc::Receiver};

use ledge_core::store::{StoreError, back_up};
use ledge_win::shell::Waker;

use crate::worker::{Wake, Worker, wait};

type Load<T> = fn(&Path) -> Result<Option<T>, StoreError>;
type Save<T> = fn(&Path, &T) -> Result<(), StoreError>;

pub struct Document<T> {
    /// `None` when the file could be neither read nor copied: saving would lose what it holds.
    saver: Option<Worker<T, ()>>,
}

impl<T: Default + Send + 'static> Document<T> {
    /// Reads the file; a missing one gives the default value. One that is damaged is copied first.
    pub fn open(path: &Path, waker: Waker, (load, save): (Load<T>, Save<T>)) -> (T, Self) {
        let (value, can_save) = match load(path) {
            Ok(value) => (value.unwrap_or_default(), true),
            Err(error) => {
                eprintln!("ledge: {error}");
                (T::default(), back_up(path).is_ok())
            }
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let saver = can_save.then(|| {
            let target = path.to_owned();
            Worker::start(&name, waker, move |changes, _| run(&target, changes, save)).writing()
        });
        (value, Self { saver })
    }

    pub fn save(&self, value: T) {
        let is_sent = self.saver.as_ref().is_some_and(|saver| saver.send(value));
        if !is_sent {
            eprintln!("ledge: this change lasts until Ledge closes");
        }
    }
}

/// Writes the last of the values received together.
fn run<T>(path: &Path, changes: &Receiver<T>, save: Save<T>) {
    while let Wake::Request(first) = wait(changes, None) {
        let latest = changes.try_iter().last().unwrap_or(first);
        if let Err(error) = save(path, &latest) {
            eprintln!("ledge: {error}");
        }
    }
}
