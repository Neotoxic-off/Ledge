//! Dragging a shared window onto the place of another one, or pulling its border.

use ledge_core::{
    geometry::Rect,
    tiling::{Pull, Splits, is_resize},
};
use ledge_win::{
    surface::{Bounds, pointer_position},
    windows_list::{self, WindowChange, WindowId},
};

use super::{
    Tiling, Zone,
    board::{self, Board},
    mover::{Limit, Move},
};
use crate::features::placement::to_rect;

/// A shared window that the user is dragging.
pub(super) struct Drag {
    window: WindowId,
    start: Bounds,
    now: Bounds,
    /// Those of the start: each step begins again from them, so a cancelled drag gives them back.
    splits: Splits,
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
}

impl Tiling {
    /// Takes the drags that started and ended.
    pub(super) fn follow_drags(&self) {
        for change in self.changes.take() {
            match change {
                WindowChange::MoveStarted(window) => self.take_in_hand(window),
                WindowChange::Moved(window) => {
                    self.in_hand.set(None);
                    if let Some(drag) = self.drag.take().filter(|drag| drag.window == window) {
                        self.end_drag(drag);
                    }
                    self.settling.request(());
                }
                _ => self.settling.request(()),
            }
        }
    }

    fn take_in_hand(&self, window: WindowId) {
        self.in_hand.set(Some(window));
        // A window still on its way no longer pulls against the hand.
        self.send(Vec::new(), Some(window));
        let drag = self.start_drag(window);
        self.drag.replace(drag);
    }

    fn start_drag(&self, window: WindowId) -> Option<Drag> {
        let start = windows_list::visible_bounds(window).ok()?;
        let boards = self.boards.borrow();
        let (board, _) = board::find(&boards, window)?;
        Some(Drag {
            window,
            start,
            now: start,
            splits: self.fitted(&boards[board]),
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
            room.pull(&drag.splits, &pull, &self.least(board))
        });
        let pulled = match splits {
            Some(_) => Pulled::Split,
            None => Pulled::Nothing,
        };
        board.splits = splits.unwrap_or_else(|| drag.splits.clone());
        pulled
    }

    /// The windows settle again around the sizes that programs refused.
    pub(super) fn learn_limits(&self, limits: &[Limit]) {
        let before = self.all_zones();
        self.limits.borrow_mut().learn(limits);
        self.split_again();
        if self.is_dragging() {
            return;
        }
        let mut boards = self.boards.borrow_mut();
        for (board, former) in boards.iter_mut().zip(before) {
            self.make_room(board);
            if self.zones(board) != former {
                self.arrange(board);
            }
        }
    }

    /// The border that the user has just let go goes as far as the limits allow.
    fn split_again(&self) {
        let held = self.drag.borrow();
        let Some(drag) = held.as_ref().filter(|drag| drag.phase == Phase::Settling) else {
            return;
        };
        let mut boards = self.boards.borrow_mut();
        if let Some((index, _)) = board::find(&boards, drag.window) {
            self.split(&mut boards[index], drag);
        }
    }

    fn all_zones(&self) -> Vec<Vec<Rect>> {
        let boards = self.boards.borrow();
        boards.iter().map(|board| self.zones(board)).collect()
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
