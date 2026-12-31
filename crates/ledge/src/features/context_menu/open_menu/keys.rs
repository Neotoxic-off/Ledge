//! How the keyboard moves through the menus.

use ledge_win::{
    automation::Assist,
    surface::{Key, KeyPress},
};

use super::{Next, OpenMenu};
use crate::features::context_menu::{level::Means, rows::Act};

impl OpenMenu {
    /// Does what a screen reader asks of a menu.
    pub(super) fn assist(&mut self, level: usize, assist: Assist) -> Next {
        let menu = &mut self.levels[level];
        match assist {
            Assist::Listen => menu.draw_again(),
            Assist::Focus(id) => {
                if let Some(row) = menu.row_with_id(id) {
                    menu.select(Some(row), Means::Keyboard);
                    self.active = level;
                }
            }
            Assist::Use(id) => {
                if let Some(row) = menu.row_with_id(id) {
                    return self.choose(level, row, Means::Keyboard);
                }
            }
            Assist::Set(..) => {}
        }
        Next::Stay
    }

    pub(super) fn press_key(&mut self, press: KeyPress) -> Next {
        let Some(level) = self.levels.get_mut(self.active) else {
            return Next::Stay;
        };
        match press.key {
            Key::Up => level.step(false),
            Key::Down | Key::Tab => level.step(true),
            Key::Home => {
                level.select(None, Means::Keyboard);
                level.step(true);
            }
            Key::End => {
                level.select(None, Means::Keyboard);
                level.step(false);
            }
            Key::Left | Key::Escape => return self.go_back(press.key),
            Key::Right => {
                if let Some(row) = level.selected()
                    && let Some(Act::Open(_)) = level.act(row)
                {
                    return self.choose(self.active, row, Means::Keyboard);
                }
            }
            Key::Enter | Key::Space => {
                if let Some(row) = level.selected() {
                    return self.choose(self.active, row, Means::Keyboard);
                }
            }
            Key::Character(character) => return self.press_character(character),
            _ => {}
        }
        Next::Stay
    }

    /// Closes the submenu that has the keyboard. Escape closes the first menu too.
    fn go_back(&mut self, key: Key) -> Next {
        if self.active == 0 {
            return if key == Key::Escape {
                Next::Close
            } else {
                Next::Stay
            };
        }
        self.levels.truncate(self.active);
        self.active -= 1;
        self.pending = None;
        self.awaited = None;
        Next::Stay
    }

    /// Chooses the only row with this access key, or goes to the next of them.
    fn press_character(&mut self, character: char) -> Next {
        let level = &mut self.levels[self.active];
        match *level.rows_for_key(character).as_slice() {
            [] => Next::Stay,
            [only] => {
                level.select(Some(only), Means::Keyboard);
                self.choose(self.active, only, Means::Keyboard)
            }
            [next, ..] => {
                level.select(Some(next), Means::Keyboard);
                Next::Stay
            }
        }
    }
}
