//! Windows that share a screen: their order, their layout and the way back.

mod active_border;
mod apart;
mod automatic;
mod board;
mod drag;
mod drop_zone;
mod limits;
mod mover;
mod steps;
mod tab_strips;
mod view;

use std::{
    cell::{Cell, RefCell},
    iter,
    rc::Rc,
    time::Instant,
};

use ledge_core::{
    geometry::Rect,
    identity::{AppId, MonitorId},
    settings::{Feature, Settings},
    tiling::{Direction, Gaps, Layout, Room, Splits, Step, centred},
};
use ledge_win::{
    shell::Waker,
    windows_list::{self, Sizing, WindowChange, WindowId, WindowInfo, WindowState, WindowWatcher},
};

use super::placement::{Display, display_of, displays};
use crate::{preferences::Preferences, worker::Worker};
use active_border::ActiveBorder;
use automatic::Order;
use board::{Board, Candidates, Place, Tile};
pub use board::{Zone, pixels, scaled};
use drag::Drag;
pub use drop_zone::DropZone;
use limits::Limits;
pub use mover::Move;
use mover::{Arrangement, ROUNDING, Report};
pub use steps::go_to;
pub use tab_strips::TabStrips;
use tab_strips::strip_height;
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
    /// In the order of the zones, in a circle.
    FocusBeside(Step),
    /// The window that was active before this one.
    FocusLast,
    /// Moves the border next to the window.
    Resize(Direction),
    /// From side by side to stacked, and back.
    TurnSplit,
    /// The two sides of the split change places.
    SwapSplit,
    /// Where the next window opens.
    ChooseSide(Direction),
    Group(Direction),
    ShowTab(Step),
    LeaveGroup,
    Dissolve,
    /// The window changes places with the main one.
    Promote,
    /// The main area takes one window more, or less.
    Mains(Step),
    OwnSize,
    NextScreen,
}

/// Which windows share a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Not those that fill the screen or that the user let float.
    Standing,
    All,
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
    limits: RefCell<Limits>,
    mover: Worker<Arrangement, Report>,
    refused: RefCell<Vec<WindowId>>,
    /// The windows that lie over the others for a while. Their place is kept.
    covering: RefCell<Vec<WindowId>>,
    active_border: ActiveBorder,
    /// The settings as they were last applied.
    followed: RefCell<Option<Rc<Settings>>>,
    /// The window that the user moves, shared or not.
    in_hand: Cell<Option<WindowId>>,
    /// When windows were last sent to their place.
    arranged: Cell<Option<Instant>>,
    order: RefCell<Order>,
    /// The windows that had the focus, the latest first.
    recent: RefCell<Vec<WindowId>>,
    /// When a window last left for another screen.
    crossing: Cell<Option<Instant>>,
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
                WindowChange::Renamed(_) | WindowChange::Displaced(_)
            ) {
                queue.borrow_mut().push(change);
                waker.wake();
            }
        })?;
        Ok(Self {
            preferences,
            boards: RefCell::default(),
            drag: RefCell::default(),
            limits: RefCell::default(),
            mover: Worker::start("window mover", waker, mover::run),
            refused: RefCell::default(),
            covering: RefCell::default(),
            active_border: ActiveBorder::new(waker),
            followed: RefCell::default(),
            in_hand: Cell::default(),
            arranged: Cell::default(),
            order: RefCell::default(),
            recent: RefCell::default(),
            crossing: Cell::default(),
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
                Report::Limits(limits) => self.learn_limits(&limits),
            }
        }
        self.active_border.poll();
        self.follow_drags();
        if self.settling.updates().last().is_some() {
            self.follow_windows();
        }
    }

    /// Forgets the windows that closed. The others take their room when windows share the screen by themselves.
    pub fn forget_closed(&self) {
        let mut boards = self.boards.borrow_mut();
        for board in boards.iter_mut() {
            let count = board.window_count();
            board.retain(|tile| is_open(tile.window));
            if board.window_count() == count {
                continue;
            }
            let front: Vec<WindowId> = open_windows().iter().map(|window| window.id).collect();
            board.show_front(&front);
            if self.is_automatic() {
                self.look_at_active(board);
                self.arrange(board);
            }
        }
        boards.retain(|board| !board.places.is_empty());
        self.limits.borrow_mut().forget_closed();
    }

    /// The windows of a screen, sharing it or ready to.
    pub fn overview(&self, display: &Display) -> Overview {
        let monitor = &display.screen.monitor;
        let shared = self.with_board(monitor, |board| Overview {
            layout: board.layout,
            apps: apps_of(board.places.iter().map(Place::shown)),
            left_alone: self.left_alone(board),
            sharing: Sharing::Active,
        });
        shared.unwrap_or_else(|| {
            let candidates = Candidates::among(&open_windows(), display, &[]);
            Overview {
                layout: self.layout_of(monitor),
                apps: apps_of(candidates.tiles.iter()),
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
            TileCommand::Step(step) => self.step(step),
        }
    }

    /// Shares a screen between its windows, with the layout given or the one it already has. The first time, those
    /// that filled it or floated join the others.
    pub fn share(&self, monitor: &MonitorId, layout: Option<Layout>) {
        let displays = displays();
        let Some(display) = display_of(&displays, monitor) else {
            return;
        };
        self.preferences.change(|settings| {
            settings.manual_screens.retain(|other| other != monitor);
            if let Some(chosen) = layout {
                settings.layouts.insert(monitor.clone(), chosen);
            }
        });
        let is_new_layout = layout.is_some() && self.with_board(monitor, |_| ()).is_some();
        let reach = if is_new_layout {
            Reach::Standing
        } else {
            Reach::All
        };
        let candidates = self.candidates(display, &open_windows(), reach);
        self.place(display.clone(), layout, candidates, reach);
    }

    fn place(
        &self,
        display: Display,
        layout: Option<Layout>,
        candidates: Candidates,
        reach: Reach,
    ) {
        self.drag.take();
        let monitor = display.screen.monitor.clone();
        let previous = self.take_board(&monitor);
        let first = previous.is_none().then(|| self.layout_of(&monitor));
        let mut board = Board::new(display, layout.or(first), candidates, previous);
        self.make_room(&mut board);
        self.look_at_active(&mut board);
        self.move_tiles(&board, reach);
        if !board.places.is_empty() {
            self.boards.borrow_mut().push(board);
        }
    }

    /// Gives every window of a screen its former place back. It is then arranged only on request.
    pub fn undo(&self, monitor: &MonitorId) {
        self.drag.take();
        self.preferences.change(|settings| {
            settings.manual_screens.retain(|other| other != monitor);
            settings.manual_screens.push(monitor.clone());
        });
        if let Some(board) = self.take_board(monitor) {
            self.send(board.tiles().map(Tile::way_back).collect(), None);
        }
    }

    fn layout_of(&self, monitor: &MonitorId) -> Layout {
        let settings = self.preferences.get();
        settings
            .layouts
            .get(monitor)
            .copied()
            .unwrap_or(Layout::START)
    }

    fn take_board(&self, monitor: &MonitorId) -> Option<Board> {
        let mut boards = self.boards.borrow_mut();
        let known = boards
            .iter()
            .position(|board| board.display.screen.monitor == *monitor);
        known
            .map(|index| boards.remove(index))
            .or_else(|| self.order.borrow_mut().take_absent(monitor))
    }

    /// The last windows leave the others while a program would have less room than it needs.
    fn make_room(&self, board: &mut Board) {
        self.limits.borrow_mut().ask(board.tiles());
        let mut back = Vec::new();
        while board.places.len() > 1 && !self.has_room(board) {
            for tile in board.remove(board.places.len() - 1).into_items() {
                board.crowded.push(tile.window);
                let reason = format!("{} needs more room", tile.title);
                board.left_alone.push(reason);
                back.push(tile.way_back());
            }
        }
        if !back.is_empty() {
            self.send(back, None);
        }
    }

    fn has_room(&self, board: &Board) -> bool {
        // Nobody has less room there because of the others.
        if !board.layout.keeps_apart() {
            return true;
        }
        let is_enough = |(zone, (width, height)): (Rect, (i32, i32))| {
            zone.width + ROUNDING >= width && zone.height + ROUNDING >= height
        };
        let zones = self.zones(board).into_iter();
        zones.zip(self.least(board)).all(is_enough)
    }

    fn room(&self, board: &Board) -> Room {
        let settings = self.preferences.get();
        let is_alone = board.places.len() == 1 && settings.feature(Feature::SmartGaps).is_on();
        board.room(if is_alone {
            Gaps::NONE
        } else {
            settings.tiling_gaps
        })
    }

    fn zones(&self, board: &Board) -> Vec<Rect> {
        self.room(board).windows(&self.fitted(board))
    }

    /// Where each window of a place goes in its zone: under the tabs, and in the middle when it keeps its own size.
    fn spots<'b>(&self, board: &Board, place: &'b Place, zone: Rect) -> Vec<(&'b Tile, Rect)> {
        let strip = strip_height(place, board.display.scale);
        let room = Rect::new(zone.x, zone.y + strip, zone.width, zone.height - strip);
        let order = self.order.borrow();
        let spot = |tile: &Tile| {
            let size = order.own_size(tile.window);
            size.map_or(room, |size| centred(room, size))
        };
        let tiles = place.items().iter();
        tiles.map(|tile| (tile, spot(tile))).collect()
    }

    fn all_spots<'b>(&self, board: &'b Board) -> Vec<(&'b Tile, Rect)> {
        let places = board.places.iter().zip(self.zones(board));
        places
            .flat_map(|(place, zone)| self.spots(board, place, zone))
            .collect()
    }

    /// The shares of a board, with enough room for the programs that need more.
    fn fitted(&self, board: &Board) -> Splits {
        self.room(board).fit(&board.splits, &self.least(board))
    }

    fn least(&self, board: &Board) -> Vec<(i32, i32)> {
        self.limits.borrow().of(board)
    }

    /// Sends the windows to their zones, except those that fill the screen for now.
    fn arrange(&self, board: &Board) {
        self.move_tiles(board, Reach::Standing);
    }

    fn move_tiles(&self, board: &Board, reach: Reach) {
        let moves = self
            .all_spots(board)
            .into_iter()
            .filter(|(tile, _)| reach == Reach::All || self.stands(tile.window))
            .map(|(tile, spot)| tile.go_to(spot));
        self.send(moves.collect(), None);
        self.cover_waiting(board);
    }

    /// Puts the windows out of sight of a strip behind those that it shows.
    fn cover_waiting(&self, board: &Board) {
        for index in self.room(board).waiting(&self.fitted(board)) {
            let place = &board.places[index];
            let shown = place.shown().window;
            let others = place.items().iter().map(|tile| tile.window);
            for window in iter::once(shown).chain(others.filter(|other| *other != shown)) {
                // A window that has just closed has nothing to cover.
                let _is_behind = windows_list::send_to_back(window);
            }
        }
    }

    /// Slides a strip to the active window, if it is there.
    fn look_at_active(&self, board: &mut Board) {
        let active = windows_list::foreground().and_then(|window| board.place_of(window));
        if let Some(place) = active.filter(|_| board.layout == Layout::Scroller) {
            let mut splits = self.fitted(board);
            self.room(board).look_at(&mut splits, place);
            board.splits = splits;
        }
    }

    /// `held` is the window whose border the user pulls, if any.
    fn send(&self, moves: Vec<Move>, held: Option<WindowId>) {
        self.arranged.set(Some(Instant::now()));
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
        sentences.extend(
            board
                .tiles()
                .filter(is_refused)
                .map(|tile| format!("{} refused to move", tile.title)),
        );
        sentences
    }

    fn with_board<T>(&self, monitor: &MonitorId, read: impl FnOnce(&Board) -> T) -> Option<T> {
        self.boards
            .borrow()
            .iter()
            .find(|board| board.display.screen.monitor == *monitor)
            .map(read)
    }
}

fn apps_of<'a>(tiles: impl Iterator<Item = &'a Tile>) -> Vec<Option<AppId>> {
    tiles.map(|tile| tile.app.clone()).collect()
}

fn is_open(window: WindowId) -> bool {
    windows_list::visible_bounds(window).is_ok()
}

/// False for a window that is minimised or fills the screen: it keeps its place on the board, and nobody moves it.
fn stands(window: WindowId) -> bool {
    windows_list::state(window) == WindowState::Normal
        && windows_list::sizing(window) == Sizing::Resizable
}

fn open_windows() -> Vec<WindowInfo> {
    windows_list::list().unwrap_or_else(|error| {
        eprintln!("ledge: cannot list the open windows: {error}");
        Vec::new()
    })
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
