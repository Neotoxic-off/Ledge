//! The window under the pointer takes the keyboard.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    time::Duration,
};

use ledge_core::switch::Switch;
use ledge_win::pointer_focus::{self, JOURNAL_FILE};

/// A window that the pointer only crosses keeps out of the way.
const DELAY: Duration = Duration::from_millis(200);

pub struct PointerFocus {
    journal: PathBuf,
    switch: Cell<Switch>,
    is_held: Cell<bool>,
}

impl PointerFocus {
    pub fn new(folder: &Path) -> Self {
        Self {
            journal: folder.join(JOURNAL_FILE),
            switch: Cell::default(),
            is_held: Cell::default(),
        }
    }

    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) == switch {
            return;
        }
        self.is_held.set(false);
        let done = match switch {
            Switch::On => pointer_focus::start(&self.journal, DELAY),
            Switch::Off => pointer_focus::give_back(&self.journal),
        };
        report(done);
    }

    /// Leaves the keyboard where it is, for example while a panel has it.
    pub fn hold(&self, is_held: bool) {
        if !self.switch.get().is_on() || self.is_held.replace(is_held) == is_held {
            return;
        }
        report(if is_held {
            pointer_focus::pause()
        } else {
            pointer_focus::resume()
        });
    }
}

fn report(done: ledge_win::Result<()>) {
    if let Err(error) = done {
        eprintln!("ledge: the focus cannot follow the mouse: {error}");
    }
}
