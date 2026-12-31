//! The user's settings, shared by the whole interface and saved in the background.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::Receiver,
};

use ledge_core::settings::Settings;
use ledge_win::shell::Waker;

use crate::worker::{Wake, Worker, wait};

pub struct Preferences {
    settings: RefCell<Rc<Settings>>,
    /// `None` when the file could not be read: saving would lose what it holds.
    saver: Option<Worker<Settings, ()>>,
}

impl Preferences {
    /// Reads the file; a missing one gives the defaults.
    pub fn load(path: PathBuf, waker: Waker) -> Self {
        let loaded = match Settings::load(&path) {
            Ok(loaded) => loaded,
            Err(error) => {
                eprintln!("ledge: the settings are not used and will not be saved: {error}");
                return Self {
                    settings: RefCell::default(),
                    saver: None,
                };
            }
        };
        for warning in &loaded.warnings {
            eprintln!("ledge: setting {}: {}", warning.field, warning.message);
        }
        let saver =
            Worker::start("settings", waker, move |changes, _| save(&path, changes)).writing();
        Self {
            settings: RefCell::new(Rc::new(loaded.settings)),
            saver: Some(saver),
        }
    }

    /// The settings as they are now. A later change does not touch what this returned, so it may be
    /// kept while settings change.
    pub fn get(&self) -> Rc<Settings> {
        Rc::clone(&self.settings.borrow())
    }

    /// Applies a change at once and saves it soon after.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) {
        change(Rc::make_mut(&mut self.settings.borrow_mut()));
        let is_saved = self
            .saver
            .as_ref()
            .is_some_and(|saver| saver.send(self.get().as_ref().clone()));
        if !is_saved {
            eprintln!("ledge: this change of the settings lasts until Ledge closes");
        }
    }
}

/// Writes the last of the changes received together.
fn save(path: &Path, changes: &Receiver<Settings>) {
    while let Wake::Request(first) = wait(changes, None) {
        let latest = changes.try_iter().last().unwrap_or(first);
        if let Err(error) = latest.save(path) {
            eprintln!("ledge: cannot save the settings: {error}");
        }
    }
}
