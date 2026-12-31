//! The smallest size that each program accepts, as far as it showed.

use std::collections::HashMap;

use ledge_win::windows_list::{self, WindowId};

use super::{
    board::{Board, Tile, pixels},
    mover::Limit,
};

/// The smallest width and height a shared window gets, unless its program asks for more.
const LEAST_SIZE: (i32, i32) = (200, 120);

#[derive(Debug, Default)]
pub(super) struct Limits(HashMap<WindowId, (i32, i32)>);

impl Limits {
    pub fn learn(&mut self, limits: &[Limit]) {
        for limit in limits {
            let known = self.0.entry(limit.window).or_default();
            *known = larger(*known, limit.size);
        }
    }

    /// Asks the programs that were not asked yet.
    pub fn ask(&mut self, tiles: &[Tile]) {
        for tile in tiles {
            let ask = || windows_list::least_size(tile.window).unwrap_or_default();
            self.0.entry(tile.window).or_insert_with(ask);
        }
    }

    /// The smallest size of each window of a board.
    pub fn of(&self, board: &Board) -> Vec<(i32, i32)> {
        let scale = board.display.scale;
        let usual = (pixels(LEAST_SIZE.0, scale), pixels(LEAST_SIZE.1, scale));
        let least = |window: &WindowId| self.0.get(window).copied().unwrap_or_default();
        let tiles = board.tiles.iter();
        tiles
            .map(|tile| larger(usual, least(&tile.window)))
            .collect()
    }

    pub fn forget_closed(&mut self) {
        self.0
            .retain(|window, _| windows_list::visible_bounds(*window).is_ok());
    }
}

fn larger(one: (i32, i32), other: (i32, i32)) -> (i32, i32) {
    (one.0.max(other.0), one.1.max(other.1))
}
