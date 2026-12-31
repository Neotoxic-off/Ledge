//! Dragging a shared window onto the place of another one, or pulling its border.

use ledge_core::tiling::{Pull, Splits, is_resize};
use ledge_win::{
    surface::{Bounds, pointer_position},
    windows_list::{self, WindowChange, WindowId},
};

use super::{
    Tiling, Zone,
    board::{self, Board, pixels},
    mover::{Limit, Move},
};
use crate::features::placement::to_rect;

/// The smallest width and height a shared window gets, unless its program asks for more.
const LEAST_SIZE: (i32, i32) = (200, 120);

/// A shared window that the user is dragging.
pub(super) struct Drag {
    window: WindowId,
    start: Bounds,
    now: Bounds,
    /// Those of the start: each step begins again from them, so a cancelled drag gives them back.
    splits: Splits,
    /// What the programs refused during this drag.
    limits: Vec<Limit>,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Held,
    /// The user let go of a border. A program may still refuse its new size.
    Settling,
}

/// Whether the user pulls a border with other windows behind it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pulled {
    Split,
    Nothing,
}

impl Drag {
    fn is_resize(&self) -> bool {
        is_resize(to_rect(self.start), to_rect(self.now))
    }

    fn is_move(&self) -> bool {
        self.now != self.start && !self.is_resize()
    }

    /// The smallest size of each window of a board.
    fn least(&self, board: &Board) -> Vec<(i32, i32)> {
        let scale = board.display.scale;
        let usual = (pixels(LEAST_SIZE.0, scale), pixels(LEAST_SIZE.1, scale));
        let least = |window: WindowId| {
            let limits = self.limits.iter().filter(|limit| limit.window == window);
            limits.fold(usual, |(width, height), limit| {
                (width.max(limit.size.0), height.max(limit.size.1))
            })
        };
        board.tiles.iter().map(|tile| least(tile.window)).collect()
    }
}

impl Tiling {
    /// Takes the drags that started and ended.
    pub(super) fn follow_drags(&self) {
        for change in self.changes.take() {
            match change {
                WindowChange::MoveStarted(window) if self.is_shared(window) => {
                    let drag = self.start_drag(window);
                    self.drag.replace(drag);
                }
                WindowChange::Moved(window) => {
                    if let Some(drag) = self.drag.take().filter(|drag| drag.window == window) {
                        self.end_drag(drag);
                    }
                    self.settling.request(());
                }
                WindowChange::Vanished(window) if !self.is_shared(window) => {}
                _ => self.settling.request(()),
            }
        }
    }

    fn start_drag(&self, window: WindowId) -> Option<Drag> {
        let start = windows_list::visible_bounds(window).ok()?;
        let boards = self.boards.borrow();
        let (board, _) = board::find(&boards, window)?;
        Some(Drag {
            window,
            start,
            now: start,
            splits: boards[board].splits.clone(),
            limits: Vec::new(),
            phase: Phase::Held,
        })
    }

    /// Keeps the neighbours against the border that the user pulls.
    pub fn follow_resize(&self) {
        let mut held = self.drag.borrow_mut();
        let Some(drag) = held.as_mut().filter(|drag| drag.phase == Phase::Held) else {
            return;
        };
        let Ok(now) = windows_list::visible_bounds(drag.window) else {
            *held = None;
            return;
        };
        drag.now = now;
        let mut boards = self.boards.borrow_mut();
        let Some((index, _)) = board::find(&boards, drag.window) else {
            return;
        };
        let board = &mut boards[index];
        let before = self.zones(board);
        self.split(board, drag);
        let zones = self.zones(board).into_iter().zip(before);
        let moves: Vec<Move> = board
            .tiles
            .iter()
            .zip(zones)
            .filter(|(tile, (zone, former))| zone != former && tile.window != drag.window)
            .map(|(tile, (zone, _))| tile.go_to(zone))
            .collect();
        if !moves.is_empty() {
            self.send(moves, Some(drag.window));
        }
    }

    /// Gives a board the splits that the drag asks for.
    fn split(&self, board: &mut Board, drag: &Drag) -> Pulled {
        let position = board
            .tiles
            .iter()
            .position(|tile| tile.window == drag.window);
        let splits = position.and_then(|window| {
            let pull = Pull {
                window,
                before: to_rect(drag.start),
                now: to_rect(drag.now),
            };
            let room = board.room(self.preferences.get().tiling_gap);
            room.pull(&drag.splits, &pull, &drag.least(board))
        });
        let pulled = match splits {
            Some(_) => Pulled::Split,
            None => Pulled::Nothing,
        };
        board.splits = splits.unwrap_or_else(|| drag.splits.clone());
        pulled
    }

    /// Takes the sizes that programs refused. When the drag is over, the windows settle again around them.
    pub(super) fn learn_limits(&self, limits: Vec<Limit>) {
        let mut held = self.drag.borrow_mut();
        let Some(drag) = held.as_mut() else {
            return;
        };
        drag.limits.extend(limits);
        if drag.phase == Phase::Held {
            return;
        }
        let mut boards = self.boards.borrow_mut();
        if let Some((index, _)) = board::find(&boards, drag.window) {
            let before = self.zones(&boards[index]);
            self.split(&mut boards[index], drag);
            if self.zones(&boards[index]) != before {
                self.arrange(&boards[index]);
            }
        }
    }

    /// Where the dragged window would go, while the user drags one.
    pub fn dragged_zone(&self) -> Option<Zone> {
        let is_moving = |drag: &Drag| drag.phase == Phase::Held && drag.is_move();
        if !self.drag.borrow().as_ref().is_some_and(is_moving) {
            return None;
        }
        let (board, index) = self.zone_under_pointer()?;
        let boards = self.boards.borrow();
        let board = boards.get(board)?;
        Some(Zone {
            area: *self.zones(board).get(index)?,
            scale: board.display.scale,
        })
    }

    pub fn is_dragging(&self) -> bool {
        let drag = self.drag.borrow();
        drag.as_ref().is_some_and(|drag| drag.phase == Phase::Held)
    }

    fn end_drag(&self, mut drag: Drag) {
        let Ok(now) = windows_list::visible_bounds(drag.window) else {
            return;
        };
        drag.now = now;
        let mut boards = self.boards.borrow_mut();
        let Some((index, _)) = board::find(&boards, drag.window) else {
            return;
        };
        let board = &mut boards[index];
        let has_followed = board.splits != drag.splits;
        let pulled = self.split(board, &drag);
        if drag.is_move() {
            drop(boards);
            self.drop_window(drag.window);
        } else if has_followed || pulled == Pulled::Split {
            self.arrange(board);
            drag.phase = Phase::Settling;
            self.drag.replace(Some(drag));
        }
    }

    fn drop_window(&self, window: WindowId) {
        let target = self.zone_under_pointer();
        let mut boards = self.boards.borrow_mut();
        let Some((from, index)) = board::find(&boards, window) else {
            return;
        };
        match target {
            Some((to, zone)) if to == from => boards[from].tiles.swap(index, zone),
            Some((to, zone)) => {
                let tile = boards[from].remove(index);
                boards[to].tiles.insert(zone, tile);
                self.arrange(&boards[to]);
            }
            // Dropped away from the shared screens: the window leaves the others.
            None => {
                boards[from].remove(index);
            }
        }
        self.arrange(&boards[from]);
        boards.retain(|board| !board.tiles.is_empty());
    }

    fn zone_under_pointer(&self) -> Option<(usize, usize)> {
        let pointer = pointer_position().ok()?;
        self.boards
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(index, board)| {
                board::zone_at(&self.zones(board), pointer).map(|zone| (index, zone))
            })
    }
}
