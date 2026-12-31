//! What the keyboard changes among windows that already share a screen.

use std::time::Instant;

use ledge_core::tiling::{Direction, Layout, Step, half};
use ledge_win::windows_list::{self, WindowId, WindowState};

use super::{
    Board, Candidates, Place, TileStep, Tiling, Zone, active_monitor, board, displays, open_windows,
};
use crate::features::placement::Display;

/// How far one press moves a border, in device-independent pixels.
const RESIZE_STEP: i32 = 48;
/// Enough to go back through the windows of a day.
const MOST_RECENT: usize = 32;

impl Tiling {
    pub(super) fn step(&self, step: TileStep) {
        match step {
            TileStep::NextLayout => self.next_layout(),
            TileStep::Focus(direction) => self.focus(direction),
            TileStep::Swap(direction) => self.swap(direction),
            TileStep::FocusBeside(step) => self.focus_beside(step),
            TileStep::FocusLast => self.focus_last(),
            TileStep::Resize(direction) => self.resize(direction),
            TileStep::TurnSplit => self.change_active(|board, place, _| {
                board.splits = self.room(board).turn(&board.splits, place)?;
                Some(())
            }),
            TileStep::SwapSplit => self.change_active(|board, place, _| {
                let room = self.room(board);
                board.splits = room.exchange(&board.splits, &mut board.places, place)?;
                Some(())
            }),
            TileStep::ChooseSide(side) => self.choose_side(side),
            TileStep::Group(direction) => self.group(direction),
            TileStep::ShowTab(step) => self.show_tab(step),
            TileStep::LeaveGroup => self.change_active(|board, place, window| {
                board.leave_group(window, self.longer_side(board, place))
            }),
            TileStep::Dissolve => self.change_active(|board, place, _| {
                board.dissolve(place, self.longer_side(board, place))
            }),
            TileStep::Promote => self.promote(),
            TileStep::Mains(step) => self.change_mains(step),
            TileStep::OwnSize => self.toggle_own_size(),
            TileStep::NextScreen => self.go_to_next_screen(),
        }
    }

    /// Changes the board of the active window, given its place there, then sends the windows to their zones. `None`
    /// means that nothing changed. A change that leaves a program without the room it needs is given up.
    fn change_active(&self, change: impl FnOnce(&mut Board, usize, WindowId) -> Option<()>) {
        self.drag.take();
        let Some(window) = windows_list::foreground() else {
            return;
        };
        let mut boards = self.boards.borrow_mut();
        let Some((index, place)) = board::find(&boards, window) else {
            return;
        };
        let board = &mut boards[index];
        let former = board.clone();
        if change(board, place, window).is_none() {
            return;
        }
        if self.has_room(&former) && !self.has_room(board) {
            *board = former;
            return;
        }
        self.look_at_active(board);
        self.arrange(board);
    }

    fn next_layout(&self) {
        let Some(monitor) = active_monitor() else {
            return;
        };
        let layout = self.with_board(&monitor, |board| {
            let area = board.display.screen.work_area;
            board.layout.next_for(board.places.len(), area)
        });
        if layout.is_some() {
            self.share(&monitor, layout);
        }
    }

    /// The window to go to from the active one, found on its board from its place.
    fn go_from_active(&self, find: impl FnOnce(&Board, usize) -> Option<WindowId>) {
        let target = windows_list::foreground().and_then(|window| {
            let boards = self.boards.borrow();
            let (index, place) = board::find(&boards, window)?;
            find(&boards[index], place)
        });
        if let Some(window) = target {
            go_to(window);
        }
    }

    fn focus(&self, direction: Direction) {
        self.go_from_active(|board, place| {
            let to = self.neighbour(board, place, direction)?;
            Some(board.places.get(to)?.shown().window)
        });
    }

    fn focus_beside(&self, step: Step) {
        self.go_from_active(|board, place| {
            let to = step.from(place, board.places.len());
            Some(board.places.get(to)?.shown().window)
        });
    }

    fn focus_last(&self) {
        let (front, open) = (windows_list::foreground(), open_windows());
        let is_shown = |window: &&WindowId| {
            Some(**window) != front
                && open
                    .iter()
                    .any(|other| other.id == **window && other.state != WindowState::Minimised)
        };
        let last = self.recent.borrow().iter().find(is_shown).copied();
        if let Some(window) = last {
            go_to(window);
        }
    }

    fn show_tab(&self, step: Step) {
        self.go_from_active(|board, place| {
            let group = board.places.get(place).filter(|place| place.is_group())?;
            Some(group.beside(step).window)
        });
    }

    fn neighbour(&self, board: &Board, place: usize, direction: Direction) -> Option<usize> {
        let room = self.room(board);
        room.neighbour(&self.fitted(board), place, direction)
    }

    fn swap(&self, direction: Direction) {
        self.change_active(|board, place, _| {
            let to = self.neighbour(board, place, direction)?;
            board.places.swap(place, to);
            Some(())
        });
    }

    fn group(&self, direction: Direction) {
        self.change_active(|board, place, _| {
            let to = self.neighbour(board, place, direction)?;
            board.group(place, to);
            Some(())
        });
    }

    fn resize(&self, direction: Direction) {
        self.change_active(|board, place, _| {
            let step = board::pixels(RESIZE_STEP, board.display.scale);
            let (room, least) = (self.room(board), self.least(board));
            board.splits = room.nudge(&self.fitted(board), place, (direction, step), &least)?;
            Some(())
        });
    }

    /// The same side twice gives it up.
    fn choose_side(&self, side: Direction) {
        self.change_active(|board, _, window| {
            let chosen = Some((window, side));
            board.chosen_side = chosen.filter(|_| board.chosen_side != chosen);
            None
        });
    }

    /// Where the next window opens, when the user chose it.
    pub fn chosen_zone(&self) -> Option<Zone> {
        self.boards.borrow().iter().find_map(|board| {
            let (window, side) = board.chosen_side?;
            let zone = *self.zones(board).get(board.place_of(window)?)?;
            Some(Zone {
                area: half(zone, side),
                scale: board.display.scale,
            })
        })
    }

    /// Where a window that leaves a group goes.
    fn longer_side(&self, board: &Board, place: usize) -> Direction {
        let zones = self.zones(board);
        if zones.get(place).is_some_and(|zone| zone.is_portrait()) {
            Direction::Down
        } else {
            Direction::Right
        }
    }

    /// The main window changes places with the next one.
    fn promote(&self) {
        self.change_active(|board, place, _| {
            let other = usize::from(place == 0);
            if other >= board.places.len() {
                return None;
            }
            board.places.swap(place, other);
            Some(())
        });
    }

    fn change_mains(&self, step: Step) {
        self.change_active(|board, _, _| {
            if !board.layout.has_main() {
                return None;
            }
            // Some may have left since the last time.
            let current = board.mains.min(board.places.len());
            let mains = match step {
                Step::Next => (current + 1).min(board.places.len()),
                Step::Previous => current.saturating_sub(1).max(1),
            };
            (std::mem::replace(&mut board.mains, mains) != mains).then_some(())
        });
    }

    fn toggle_own_size(&self) {
        self.change_active(|board, place, window| {
            let mut tiles = board.places.get(place)?.items().iter();
            let before = tiles.find(|tile| tile.window == window)?.before;
            let size = (before.width, before.height);
            self.order.borrow_mut().toggle_own_size(window, size);
            Some(())
        });
    }

    fn go_to_next_screen(&self) {
        let screens = displays();
        let Some(window) = windows_list::foreground().filter(|_| screens.len() > 1) else {
            return;
        };
        self.drag.take();
        let Some((place, target)) = self.leave_screen(window, &screens) else {
            return;
        };
        let monitor = target.screen.monitor.clone();
        let mut board = self.take_board(&monitor).unwrap_or_else(|| {
            let layout = self.layout_of(&monitor);
            Board::new(target, Some(layout), Candidates::default(), None)
        });
        board.places.push(place);
        self.crossing.set(Some(Instant::now()));
        self.make_room(&mut board);
        self.look_at_active(&mut board);
        self.arrange(&board);
        self.boards.borrow_mut().push(board);
    }

    /// Takes a window out of its screen, and finds the next one.
    fn leave_screen(&self, window: WindowId, screens: &[Display]) -> Option<(Place, Display)> {
        let mut boards = self.boards.borrow_mut();
        let (index, _) = board::find(&boards, window)?;
        let board = &mut boards[index];
        let monitor = &board.display.screen.monitor;
        let position = screens
            .iter()
            .position(|display| display.screen.monitor == *monitor)?;
        let target = screens.get(Step::Next.from(position, screens.len()))?;
        let tile = board.take_out(window)?;
        self.look_at_active(board);
        self.arrange(board);
        boards.retain(|other| !other.places.is_empty());
        Some((Place::one(tile), target.clone()))
    }

    /// Remembers the active window, shows it in its group, and slides its strip to it.
    pub(super) fn follow_focus(&self, window: WindowId) {
        let mut recent = self.recent.borrow_mut();
        recent.retain(|other| *other != window);
        recent.insert(0, window);
        recent.truncate(MOST_RECENT);
        let mut boards = self.boards.borrow_mut();
        let Some((index, place)) = board::find(&boards, window) else {
            return;
        };
        let board = &mut boards[index];
        board.places[place].show(|tile| tile.window == window);
        if board.layout != Layout::Scroller {
            return;
        }
        let former = board.splits.clone();
        self.look_at_active(board);
        if board.splits != former && self.in_hand.get().is_none() {
            self.arrange(board);
        }
    }
}

/// Gives the keyboard to a window.
pub fn go_to(window: WindowId) {
    if let Err(error) = windows_list::focus(window) {
        eprintln!("ledge: cannot go to the window: {error}");
    }
}
