//! The rows that the keyboard goes to.

use super::{Level, Means};

impl Level {
    /// Goes to the next entry that can be chosen, and around.
    pub fn step(&mut self, is_forward: bool) {
        let count = self.rows.len();
        let start = match (self.selected, is_forward) {
            (Some(row), _) => row,
            (None, true) => count.saturating_sub(1),
            (None, false) => 0,
        };
        let next = (1..=count)
            .map(|distance| {
                if is_forward {
                    (start + distance) % count
                } else {
                    (start + count - distance) % count
                }
            })
            .find(|&row| self.act(row).is_some());
        self.select(next, Means::Keyboard);
    }

    /// The rows that this key chooses, starting after the selected one.
    pub fn rows_for_key(&self, key: char) -> Vec<usize> {
        let count = self.rows.len();
        let start = self.selected.map_or(0, |row| row + 1);
        (0..count)
            .map(|distance| (start + distance) % count)
            .filter(|&row| self.act(row).is_some())
            .filter(|&row| {
                self.entry(row)
                    .is_some_and(|entry| entry.label.answers_to(key))
            })
            .collect()
    }
}
