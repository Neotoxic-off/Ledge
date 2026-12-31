//! Windows that share a screen: their order, their layout and the way back.

mod active_border;
mod automatic;
mod board;
mod drag;
mod drop_zone;
mod mover;
mod view;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use ledge_core::{
    geometry::Rect,
    identity::{AppId, MonitorId},
    switch::Switch,
    tiling::{Direction, Layout, neighbour},
};
use ledge_win::{
    shell::Waker,
    windows_list::{self, WindowChange, WindowId, WindowWatcher},
};

use super::placement::{Display, display_of, displays};
use crate::{preferences::Preferences, worker::Worker};
use active_border::ActiveBorder;
use automatic::Order;
pub use board::Zone;
use board::{Board, Candidates, Tile};
use drag::Drag;
pub use drop_zone::DropZone;
use mover::{Arrangement, Move, Report};
pub use view::TilingView;

/// What the keyboard asks of the tiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileCommand {
    /// The windows of the active screen share it.
    Share,
    /// The active window leaves the others, or joins them again.
    Float,
    /// Works only on windows that already share a screen.
    Step(TileStep),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileStep {
    NextLayout,
    Focus(Direction),
    Swap(Direction),
}

/// What the panel shows of a screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    pub layout: Layout,
    /// The app of each window, in the order of the zones.
    pub apps: Vec<Option<AppId>>,
    /// One sentence for each window that keeps its place.
    pub left_alone: Vec<String>,
    pub sharing: Sharing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    /// The windows share the screen: their former places can come back.
    Active,
    Possible,
}

pub struct Tiling {
    preferences: Rc<Preferences>,
    /// One for each screen whose windows share it.
    boards: RefCell<Vec<Board>>,
    drag: RefCell<Option<Drag>>,
    mover: Worker<Arrangement, Report>,
    refused: RefCell<Vec<WindowId>>,
    active_border: ActiveBorder,
    automatic: Cell<Switch>,
    order: RefCell<Order>,
    /// Tells when the windows that come and go have settled.
    settling: Worker<(), ()>,
    changes: Rc<RefCell<Vec<WindowChange>>>,
    _watcher: WindowWatcher,
}

impl Tiling {
    pub fn start(waker: Waker, preferences: Rc<Preferences>) -> ledge_win::Result<Self> {
        let changes: Rc<RefCell<Vec<WindowChange>>> = Rc::default();
        let queue = Rc::clone(&changes);
        let watcher = windows_list::watch(move |change| {
            if !matches!(
                change,
                WindowChange::Focused(_) | WindowChange::Renamed(_) | WindowChange::Displaced(_)
            ) {
                queue.borrow_mut().push(change);
                waker.wake();
            }
        })?;
        Ok(Self {
            preferences,
            boards: RefCell::default(),
            drag: RefCell::default(),
            mover: Worker::start("window mover", waker, mover::run),
            refused: RefCell::default(),
            active_border: ActiveBorder::new(waker),
            automatic: Cell::new(Switch::Off),
            order: RefCell::default(),
            settling: Worker::start("window order", waker, automatic::settle),
            changes,
            _watcher: watcher,
        })
    }

    /// Takes the drags of the user and the reports of the worker.
    pub fn poll(&self) {
        for report in self.mover.updates() {
            match report {
                Report::Refused(windows) => {
                    self.refused.replace(windows);
                }
                Report::Limits(limits) => self.learn_limits(limits),
            }
        }
        self.active_border.poll();
        self.follow_drags();
        if self.settling.updates().last().is_some() {
            self.follow_windows();
        }
    }

    /// Forgets the windows that closed. The others keep their place.
    pub fn forget_closed(&self) {
        let mut boards = self.boards.borrow_mut();
        for board in boards.iter_mut() {
            board.retain(|tile| windows_list::visible_bounds(tile.window).is_ok());
        }
        boards.retain(|board| !board.tiles.is_empty());
    }

    /// The windows of a screen, sharing it or ready to.
    pub fn overview(&self, display: &Display) -> Overview {
        let monitor = &display.screen.monitor;
        let shared = self.with_board(monitor, |board| Overview {
            layout: board.layout,
            apps: apps_of(&board.tiles),
            left_alone: self.left_alone(board),
            sharing: Sharing::Active,
        });
        shared.unwrap_or_else(|| {
            let candidates = Candidates::on(display);
            Overview {
                layout: Layout::START,
                apps: apps_of(&candidates.tiles),
                left_alone: candidates.left_alone,
                sharing: Sharing::Possible,
            }
        })
    }

    pub fn has_tiles(&self) -> bool {
        !self.boards.borrow().is_empty()
    }

    pub fn run(&self, command: TileCommand) {
        self.forget_closed();
        match command {
            TileCommand::Share => {
                if let Some(monitor) = active_monitor() {
                    self.share(&monitor, None);
                }
            }
            TileCommand::Float => self.float(),
            TileCommand::Step(TileStep::NextLayout) => {
                if let Some(monitor) = active_monitor() {
                    let layout = self.with_board(&monitor, |board| {
                        let area = board.display.screen.work_area;
                        board.layout.next_for(board.tiles.len(), area)
                    });
                    if layout.is_some() {
                        self.share(&monitor, layout);
                    }
                }
            }
            TileCommand::Step(TileStep::Focus(direction)) => self.focus(direction),
            TileCommand::Step(TileStep::Swap(direction)) => self.swap(direction),
        }
    }

    /// Shares a screen between its windows, with the layout given or the one it already has.
    pub fn share(&self, monitor: &MonitorId, layout: Option<Layout>) {
        let displays = displays();
        let Some(display) = display_of(&displays, monitor) else {
            return;
        };
        self.order.borrow_mut().wake(monitor);
        self.place(display.clone(), layout, Candidates::on(display));
    }

    fn place(&self, display: Display, layout: Option<Layout>, candidates: Candidates) {
        self.drag.take();
        let mut boards = self.boards.borrow_mut();
        let known = boards
            .iter()
            .position(|board| board.display.screen.monitor == display.screen.monitor);
        let previous = known.map(|index| boards.remove(index));
        let board = Board::new(display, layout, candidates, previous);
        self.arrange(&board);
        if !board.tiles.is_empty() {
            boards.push(board);
        }
    }

    /// Gives every window of a screen its former place back.
    pub fn undo(&self, monitor: &MonitorId) {
        self.order.borrow_mut().rest(monitor);
        self.drag.take();
        let mut boards = self.boards.borrow_mut();
        let known = boards
            .iter()
            .position(|board| board.display.screen.monitor == *monitor);
        if let Some(index) = known {
            let board = boards.remove(index);
            self.send(board.tiles.iter().map(Tile::way_back).collect(), None);
        }
    }

    fn focus(&self, direction: Direction) {
        let boards = self.boards.borrow();
        if let Some((board, _, to)) = self.neighbour(&boards, direction)
            && let Err(error) = windows_list::focus(boards[board].tiles[to].window)
        {
            eprintln!("ledge: cannot go to the next window: {error}");
        }
    }

    fn swap(&self, direction: Direction) {
        self.drag.take();
        let mut boards = self.boards.borrow_mut();
        if let Some((board, from, to)) = self.neighbour(&boards, direction) {
            boards[board].tiles.swap(from, to);
            self.arrange(&boards[board]);
        }
    }

    /// The board of the active window, its position there and the one to reach.
    fn neighbour(&self, boards: &[Board], direction: Direction) -> Option<(usize, usize, usize)> {
        let (board, from) = board::find(boards, windows_list::foreground()?)?;
        let to = neighbour(&self.zones(&boards[board]), from, direction)?;
        Some((board, from, to))
    }

    fn zones(&self, board: &Board) -> Vec<Rect> {
        board.zones(self.preferences.get().tiling_gap)
    }

    fn arrange(&self, board: &Board) {
        let zones = self.zones(board).into_iter();
        let moves = board.tiles.iter().zip(zones);
        self.send(moves.map(|(tile, zone)| tile.go_to(zone)).collect(), None);
    }

    /// `held` is the window whose border the user pulls, if any.
    fn send(&self, moves: Vec<Move>, held: Option<WindowId>) {
        let arrangement = Arrangement {
            moves,
            motion: self.preferences.get().look.motion,
            held,
        };
        if !self.mover.send(arrangement) {
            eprintln!("ledge: the thread that moves windows has stopped");
        }
    }

    fn left_alone(&self, board: &Board) -> Vec<String> {
        let refused = self.refused.borrow();
        let is_refused = |tile: &&Tile| refused.contains(&tile.window);
        let mut sentences = board.left_alone.clone();
        sentences.extend(board.tiles.iter().filter(is_refused).map(|tile| {
            let name = tile.app.as_ref().map_or("A window", |app| file_name(app));
            format!("{name} refused to move")
        }));
        sentences
    }

    fn is_shared(&self, window: WindowId) -> bool {
        board::find(&self.boards.borrow(), window).is_some()
    }

    fn with_board<T>(&self, monitor: &MonitorId, read: impl FnOnce(&Board) -> T) -> Option<T> {
        self.boards
            .borrow()
            .iter()
            .find(|board| board.display.screen.monitor == *monitor)
            .map(read)
    }
}

fn apps_of(tiles: &[Tile]) -> Vec<Option<AppId>> {
    tiles.iter().map(|tile| tile.app.clone()).collect()
}

/// The last part of a program path.
fn file_name(app: &AppId) -> &str {
    app.0.rsplit('\\').next().unwrap_or(&app.0)
}

/// The screen of the active window, or the primary one.
pub fn active_monitor() -> Option<MonitorId> {
    let foreground = windows_list::foreground();
    let windows = windows_list::list().unwrap_or_default();
    let name = windows
        .into_iter()
        .find(|window| Some(window.id) == foreground)
        .and_then(|window| window.monitor);
    match name {
        Some(name) => Some(MonitorId(name)),
        None => displays()
            .into_iter()
            .next()
            .map(|display: Display| display.screen.monitor),
    }
}
