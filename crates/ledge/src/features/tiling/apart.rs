//! What the rest of Ledge asks of the tiling for one window.

use ledge_core::spring::Motion;
use ledge_win::windows_list::{WindowChange, WindowId};

use super::{Move, Reach, Tiling, board, mover::Arrangement, stands};

impl Tiling {
    /// True for a window that shares a screen of this desktop.
    pub fn is_tiled(&self, window: WindowId) -> bool {
        board::find(&self.boards.borrow(), window).is_some()
    }

    /// The window floats from now on, where it is. Returns false when it already did.
    pub fn let_float(&self, window: WindowId) -> bool {
        let is_new = self.order.borrow_mut().let_float(window);
        self.release(window);
        is_new
    }

    /// The others take the room of a window that leaves this desktop.
    pub fn release(&self, window: WindowId) {
        let mut boards = self.boards.borrow_mut();
        if let Some((index, _)) = board::find(&boards, window) {
            boards[index].take_out(window);
            self.arrange(&boards[index]);
            boards.retain(|board| !board.places.is_empty());
        }
    }

    /// The window may share the screen again.
    pub fn take_back(&self, window: WindowId) {
        self.order.borrow_mut().take_back(window);
        self.settling.request(());
    }

    /// The window lies over the others, which keep its place, until [`Tiling::uncover`].
    pub fn cover(&self, window: WindowId) {
        let mut covering = self.covering.borrow_mut();
        if !covering.contains(&window) {
            covering.push(window);
        }
    }

    /// Brings the window back to its place among the others. Returns false when it has none.
    pub fn uncover(&self, window: WindowId) -> bool {
        self.covering.borrow_mut().retain(|other| *other != window);
        let boards = self.boards.borrow();
        let Some((index, _)) = board::find(&boards, window) else {
            return false;
        };
        self.move_tiles(&boards[index], Reach::Standing);
        true
    }

    /// False for a window that nobody may move now.
    pub(super) fn stands(&self, window: WindowId) -> bool {
        stands(window) && !self.covering.borrow().contains(&window)
    }

    /// Moves a window that floats.
    pub fn bring(&self, wanted: Move, motion: Motion) {
        self.mover.request(Arrangement {
            moves: vec![wanted],
            motion,
            held: None,
        });
    }

    /// Follows a window that the user moves with Ledge like one that Windows moves.
    pub fn tell(&self, change: WindowChange) {
        self.changes.borrow_mut().push(change);
        self.follow_drags();
    }
}
