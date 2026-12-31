//! Dragging a shared window onto the place of another one.

use ledge_win::{
    surface::{Bounds, pointer_position},
    windows_list::{self, WindowChange, WindowId},
};

use super::{
    Tiling, Zone,
    board::{self, is_resize},
};
use crate::features::placement::to_rect;

/// A shared window that the user is dragging.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    window: WindowId,
    start: Bounds,
}

impl Tiling {
    /// Takes the drags that started and ended.
    pub(super) fn follow_drags(&self) {
        for change in self.changes.take() {
            match change {
                WindowChange::MoveStarted(window) if self.is_shared(window) => {
                    let start = windows_list::visible_bounds(window).ok();
                    self.drag.set(start.map(|start| Drag { window, start }));
                }
                WindowChange::Moved(window) => {
                    if let Some(drag) = self.drag.take().filter(|drag| drag.window == window) {
                        self.drop_window(drag);
                    }
                }
                _ => {}
            }
        }
    }

    /// Where the dragged window would go, while the user drags one.
    pub fn dragged_zone(&self) -> Option<Zone> {
        let drag = self.drag.get()?;
        let Ok(now) = windows_list::visible_bounds(drag.window) else {
            self.drag.set(None);
            return None;
        };
        if now == drag.start || is_resize(to_rect(drag.start), to_rect(now)) {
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
        self.drag.get().is_some()
    }

    fn drop_window(&self, drag: Drag) {
        let Ok(now) = windows_list::visible_bounds(drag.window) else {
            return;
        };
        if now == drag.start || is_resize(to_rect(drag.start), to_rect(now)) {
            return;
        }
        let target = self.zone_under_pointer();
        let mut boards = self.boards.borrow_mut();
        let Some((from, index)) = board::find(&boards, drag.window) else {
            return;
        };
        match target {
            Some((to, zone)) if to == from => boards[from].tiles.swap(index, zone),
            Some((to, zone)) => {
                let tile = boards[from].tiles.remove(index);
                boards[to].tiles.insert(zone, tile);
                self.arrange(&boards[to]);
            }
            // Dropped away from the shared screens: the window leaves the others.
            None => {
                boards[from].tiles.remove(index);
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
