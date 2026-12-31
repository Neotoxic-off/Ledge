//! Windows that share their screen by themselves, as they open, close and change desktop.

use std::{
    rc::Rc,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use ledge_core::{
    geometry::Rect,
    identity::MonitorId,
    settings::{Feature, Settings},
    window_rules::Sharing,
};
use ledge_win::{
    virtual_desktops::{self, DesktopId},
    windows_list::{self, WindowId, WindowInfo, WindowState},
};

use super::{Board, Candidates, Move, ROUNDING, Reach, Tiling, board, is_open, open_windows};
use crate::{
    features::placement::{Display, display_of, displays, to_rect},
    worker::Reporter,
};

/// Windows come and go in bursts, for example when the desktop changes: the last one ends the burst.
const QUIET: Duration = Duration::from_millis(80);
const LONGEST_BURST: Duration = Duration::from_millis(600);

/// How long windows have to arrive before one away from its place is brought back.
const ARRIVAL: Duration = Duration::from_secs(1);

/// The boards that are not on the screens now, and the windows that the user keeps out of them.
#[derive(Default)]
pub(super) struct Order {
    desktop: Option<DesktopId>,
    /// Those of the other virtual desktops.
    parked: Vec<(DesktopId, Vec<Board>)>,
    /// Those of the screens that are off or unplugged.
    absent: Vec<Board>,
    floating: Vec<WindowId>,
}

impl Order {
    pub fn take_absent(&mut self, monitor: &MonitorId) -> Option<Board> {
        let is_there = |board: &Board| board.display.screen.monitor == *monitor;
        let index = self.absent.iter().position(is_there)?;
        Some(self.absent.swap_remove(index))
    }

    /// Returns false when the window already floats.
    pub fn let_float(&mut self, window: WindowId) -> bool {
        let is_new = !self.floating.contains(&window);
        if is_new {
            self.floating.push(window);
        }
        is_new
    }

    pub fn take_back(&mut self, window: WindowId) {
        self.floating.retain(|other| *other != window);
    }

    /// Lets the window go, or takes it back. Returns true when it now floats.
    fn toggle(&mut self, window: WindowId) -> bool {
        let count = self.floating.len();
        self.floating.retain(|other| *other != window);
        let floats = self.floating.len() == count;
        if floats {
            self.floating.push(window);
        }
        floats
    }

    /// Puts the boards of the screens that left aside, until those come back.
    fn set_aside(&mut self, displays: &[Display], boards: &mut Vec<Board>) {
        let is_gone =
            |board: &mut Board| display_of(displays, &board.display.screen.monitor).is_none();
        self.absent.extend(boards.extract_if(.., is_gone));
    }

    /// Exchanges the boards of the former desktop for those of `desktop`.
    fn go_to(&mut self, desktop: DesktopId, boards: &mut Vec<Board>) {
        let Some(former) = self.desktop.replace(desktop) else {
            return;
        };
        if former == desktop {
            return;
        }
        let known = self.parked.iter().position(|(id, _)| *id == desktop);
        let next = known.map_or_else(Vec::new, |index| self.parked.swap_remove(index).1);
        self.parked.push((former, std::mem::replace(boards, next)));
    }
}

/// Reports once each time the changes stop.
pub(super) fn settle(changes: &Receiver<()>, reporter: &Reporter<()>) {
    while wait_for_burst(changes) && reporter.report(()) {}
}

/// Returns false when no change can come any more.
fn wait_for_burst(changes: &Receiver<()>) -> bool {
    if changes.recv().is_err() {
        return false;
    }
    let started = Instant::now();
    while started.elapsed() < LONGEST_BURST && changes.recv_timeout(QUIET).is_ok() {}
    true
}

impl Tiling {
    /// Applies the settings that changed.
    pub fn follow(&self, settings: &Rc<Settings>) {
        self.active_border.follow(
            settings.feature(Feature::ActiveBorder),
            settings.look.accent,
        );
        let former = self.followed.replace(Some(Rc::clone(settings)));
        if former
            .as_ref()
            .is_some_and(|former| Rc::ptr_eq(former, settings))
        {
            return;
        }
        let was_automatic = former.as_deref().map(shares_alone);
        match (was_automatic, shares_alone(settings)) {
            (Some(true), false) => self.put_all_back(),
            (Some(false), true) => self
                .preferences
                .change(|changed| changed.manual_screens.clear()),
            _ => {}
        }
        if former.is_some_and(|former| former.tiling_gap != settings.tiling_gap) {
            for board in self.boards.borrow().iter() {
                self.arrange(board);
            }
        }
        self.settling.request(());
    }

    /// Looks at the windows again: some changes, such as a screen that comes back, are not told.
    pub fn reconcile(&self) {
        if self.in_hand.get().is_some_and(|window| !is_open(window)) {
            self.in_hand.set(None);
        }
        self.forget_closed();
        if self.is_automatic() {
            self.settling.request(());
        }
    }

    pub(super) fn is_automatic(&self) -> bool {
        shares_alone(&self.preferences.get())
    }

    /// Places the windows that came, and gives the room of those that left to the others.
    pub(super) fn follow_windows(&self) {
        self.follow_desktop();
        if !self.is_automatic() || self.in_hand.get().is_some() {
            return;
        }
        let displays = displays();
        self.order
            .borrow_mut()
            .set_aside(&displays, &mut self.boards.borrow_mut());
        let (windows, settings) = (open_windows(), self.preferences.get());
        for display in displays {
            let monitor = &display.screen.monitor;
            if settings.manual_screens.contains(monitor) {
                continue;
            }
            let candidates = self.candidates(&display, &windows, Reach::Standing);
            let is_settled = self
                .with_board(monitor, |board| {
                    board.display == display && board.holds(&candidates)
                })
                .unwrap_or(candidates.tiles.is_empty());
            if is_settled {
                self.bring_back(monitor);
            } else {
                self.place(display, None, candidates, Reach::Standing);
            }
        }
    }

    /// The windows that can share a screen now.
    pub(super) fn candidates(
        &self,
        display: &Display,
        windows: &[WindowInfo],
        reach: Reach,
    ) -> Candidates {
        let known = self.with_board(&display.screen.monitor, |board| {
            board.tiles.iter().map(|tile| tile.window).collect()
        });
        let known: Vec<WindowId> = known.unwrap_or_default();
        let mut candidates = Candidates::among(windows, display, &known);
        let settings = self.preferences.get();
        let mut order = self.order.borrow_mut();
        order.floating.retain(|window| is_open(*window));
        if reach == Reach::All {
            let is_here = |window: &WindowId| candidates.tiles.iter().any(|t| t.window == *window);
            order.floating.retain(|window| !is_here(window));
        }
        candidates.tiles.retain(|tile| {
            let decided = tile
                .app
                .as_ref()
                .and_then(|app| settings.sharing(app, &tile.title));
            let is_never = decided == Some(Sharing::Float);
            let fills = tile.state == WindowState::Maximised
                && !known.contains(&tile.window)
                && decided.is_none();
            !is_never && !order.floating.contains(&tile.window) && (reach == Reach::All || !fills)
        });
        candidates
    }

    /// Brings back, once, the windows that moved by themselves or after a full screen.
    fn bring_back(&self, monitor: &MonitorId) {
        if self.arranged.get().is_some_and(|at| at.elapsed() < ARRIVAL) {
            return;
        }
        let mut boards = self.boards.borrow_mut();
        let mut all = boards.iter_mut();
        let Some(board) = all.find(|board| board.display.screen.monitor == *monitor) else {
            return;
        };
        let zones = self.zones(board);
        let strays: Vec<Move> = board
            .tiles
            .iter()
            .zip(zones)
            .filter(|(tile, zone)| {
                !board.corrected.contains(&tile.window)
                    && self.stands(tile.window)
                    && is_away(tile.window, *zone)
            })
            .map(|(tile, zone)| tile.go_to(zone))
            .collect();
        if !strays.is_empty() {
            board
                .corrected
                .extend(strays.iter().map(|stray| stray.window));
            self.send(strays, None);
        }
    }

    /// The active window leaves the others, or joins them again.
    pub(super) fn float(&self) {
        let Some(window) = windows_list::foreground() else {
            return;
        };
        if !self.order.borrow_mut().toggle(window) {
            self.follow_windows();
            return;
        }
        let mut boards = self.boards.borrow_mut();
        if let Some((index, place)) = board::find(&boards, window) {
            let tile = boards[index].remove(place);
            self.send(vec![tile.way_back()], None);
            self.arrange(&boards[index]);
            boards.retain(|board| !board.tiles.is_empty());
        }
    }

    /// Gives every window its former place back, on all the desktops.
    fn put_all_back(&self) {
        self.drag.take();
        let order = self.order.take();
        let parked = order.parked.into_iter().flat_map(|(_, boards)| boards);
        let boards = self.boards.take().into_iter().chain(parked);
        let moves: Vec<Move> = boards
            .chain(order.absent)
            .flat_map(|board| board.tiles)
            .map(|tile| tile.way_back())
            .collect();
        self.send(moves, None);
    }

    fn follow_desktop(&self) {
        // Windows says nothing until a second desktop was made: there is only one set of boards.
        let desktop = virtual_desktops::read()
            .ok()
            .and_then(|desktops| Some(desktops.all.get(desktops.current?)?.id));
        if let Some(desktop) = desktop {
            self.order
                .borrow_mut()
                .go_to(desktop, &mut self.boards.borrow_mut());
        }
    }
}

/// Whether windows share the screens by themselves.
fn shares_alone(settings: &Settings) -> bool {
    [Feature::Tiling, Feature::AutoTiling]
        .into_iter()
        .all(|feature| settings.feature(feature).is_on())
}

/// True when a window is not where it was sent. One that rounds its size is at its place.
fn is_away(window: WindowId, zone: Rect) -> bool {
    let Ok(place) = windows_list::visible_bounds(window).map(to_rect) else {
        return false;
    };
    let is_far = |one: i32, other: i32| one.abs_diff(other) > ROUNDING.unsigned_abs();
    is_far(place.x, zone.x)
        || is_far(place.y, zone.y)
        || is_far(place.width, zone.width)
        || is_far(place.height, zone.height)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_burst_of_changes_counts_once() {
        let (sender, changes) = mpsc::channel();
        for _ in 0..5 {
            assert!(sender.send(()).is_ok());
        }
        assert!(wait_for_burst(&changes));
        assert!(changes.try_recv().is_err());
        drop(sender);
        assert!(!wait_for_burst(&changes));
    }

    #[test]
    fn each_desktop_keeps_its_boards() {
        let (first, second) = (
            DesktopId::from_bytes([1; 16]),
            DesktopId::from_bytes([2; 16]),
        );
        let mut order = Order::default();
        let mut boards = Vec::new();
        order.go_to(first, &mut boards);
        order.go_to(second, &mut boards);
        order.go_to(second, &mut boards);
        assert_eq!(order.parked, [(first, Vec::new())]);
        order.go_to(first, &mut boards);
        assert_eq!(order.parked, [(second, Vec::new())]);
    }
}
