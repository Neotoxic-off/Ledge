//! What a feature remembers, apart from the settings of the user: accounts, sources, ids.
//! Secrets never go here but in the Credential Manager.

use std::{
    cell::{Ref, RefCell},
    path::{Path, PathBuf},
};

use ledge_core::store::{back_up, load_json, save_json};
use serde::{Serialize, de::DeserializeOwned};

/// A value that is saved each time it changes.
pub struct Kept<T> {
    value: RefCell<T>,
    save: Box<dyn Fn(&T)>,
}

impl<T> Kept<T> {
    pub fn new(value: T, save: impl Fn(&T) + 'static) -> Self {
        Self {
            value: RefCell::new(value),
            save: Box::new(save),
        }
    }

    pub fn get(&self) -> Ref<'_, T> {
        self.value.borrow()
    }

    pub fn change(&self, change: impl FnOnce(&mut T)) {
        change(&mut self.value.borrow_mut());
        (self.save)(&self.value.borrow());
    }
}

impl<T: Default + Serialize + DeserializeOwned + 'static> Kept<T> {
    /// Reads a file and writes the changes to it.
    pub fn in_file(path: PathBuf) -> Self {
        let value = load(&path);
        Self::new(value, move |latest| save(&path, latest))
    }
}

/// A damaged file is copied before it can be replaced; a missing one gives the default.
pub fn load<T: Default + DeserializeOwned>(path: &Path) -> T {
    match load_json(path) {
        Ok(value) => value.unwrap_or_default(),
        Err(error) => {
            eprintln!("ledge: {error}");
            if let Err(lost) = back_up(path) {
                eprintln!("ledge: {lost}");
            }
            T::default()
        }
    }
}

fn save<T: Serialize>(path: &Path, value: &T) {
    if let Err(error) = save_json(path, value) {
        eprintln!("ledge: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use super::*;

    #[test]
    fn a_change_is_saved_at_once() {
        let saved = Rc::new(Cell::new(0));
        let target = Rc::clone(&saved);
        let kept = Kept::new(1, move |value| target.set(*value));
        kept.change(|value| *value = 5);
        assert_eq!((*kept.get(), saved.get()), (5, 5));
    }
}
