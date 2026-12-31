//! How the pointer moves through the menus.

use std::time::Instant;

use super::{OpenMenu, Pending, SUBMENU_DELAY};
use crate::features::context_menu::{aim::is_heading_to, level::Means};

impl OpenMenu {
    pub(super) fn move_pointer(&mut self, level: usize, x: i32, y: i32) {
        let row = self.levels[level].row_at(x, y);
        let place = self.levels[level].on_screen(x, y);
        let previous = self.pointer.replace(place).unwrap_or(place);
        let due = Instant::now() + SUBMENU_DELAY;
        let pending = row.map(|row| Pending {
            level,
            row,
            due,
            means: Means::Pointer,
        });
        if let Some(submenu) = self.levels.get(level + 1) {
            let is_opener = row == submenu.opener;
            if !is_opener && is_heading_to(submenu.bounds(), previous, place) {
                // The pointer only crosses this row, unless it stops on it.
                self.pending = pending;
                return;
            }
        }
        self.active = level;
        self.select_openers(level);
        if self.levels[level].selected() != row {
            self.pending = pending;
            self.levels[level].select(row, Means::Pointer);
        } else if self
            .pending
            .is_some_and(|waiting| (waiting.level, Some(waiting.row)) != (level, row))
        {
            // The pointer came back from a row that it only crossed.
            self.pending = None;
        }
    }

    /// The row that opened each submenu stays selected while the pointer is further.
    fn select_openers(&mut self, level: usize) {
        for index in 0..level {
            let opener = self.levels[index + 1].opener;
            self.levels[index].select(opener, Means::Pointer);
        }
    }

    pub(super) fn leave(&mut self, level: usize) {
        let opener = self.levels.get(level + 1).and_then(|next| next.opener);
        self.levels[level].select(opener, Means::Pointer);
        self.pending = self.pending.filter(|pending| pending.level != level);
    }
}
