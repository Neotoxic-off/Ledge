//! Windows that share their screen by themselves, as they open, close and change desktop.

use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use ledge_core::{
    identity::MonitorId,
    settings::{Feature, Settings},
    switch::Switch,
};
use ledge_win::{
    virtual_desktops::{self, DesktopId},
    windows_list::{self, WindowId, WindowState},
};

use super::{Board, Candidates, Tiling, board};
use crate::{features::placement::displays, worker::Reporter};

/// Windows come and go in bursts, for example when the desktop changes: the last one ends the burst.
const QUIET: Duration = Duration::from_millis(120);
const LONGEST_BURST: Duration = Duration::from_millis(600);

/// The boards of the desktop on the screen and of the others, and what the user keeps out of them.
#[derive(Default)]
pub(super) struct Order {
    desktop: Option<DesktopId>,
    parked: Vec<(DesktopId, Vec<Board>)>,
    floating: Vec<WindowId>,
    /// The screens whose windows the user put back.
    resting: Vec<MonitorId>,
}

impl Order {
    pub fn rest(&mut self, monitor: &MonitorId) {
        self.wake(monitor);
        self.resting.push(monitor.clone());
    }

    pub fn wake(&mut self, monitor: &MonitorId) {
        self.resting.retain(|other| other != monitor);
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
    /// Applies the switches and the accent of the settings.
    pub fn follow(&self, settings: &Settings) {
        self.active_border.follow(
            settings.feature(Feature::ActiveBorder),
            settings.look.accent,
        );
        let is_automatic = [Feature::Tiling, Feature::AutoTiling]
            .into_iter()
            .all(|feature| settings.feature(feature).is_on());
        let switch = Switch::from(is_automatic);
        if self.automatic.replace(switch) != switch {
            self.settling.request(());
        }
    }

    /// Places the windows that came, and gives the room of those that left to the others.
    pub(super) fn follow_windows(&self) {
        self.follow_desktop();
        if !self.automatic.get().is_on() || self.is_dragging() {
            return;
        }
        for display in displays() {
            let monitor = &display.screen.monitor;
            if self.order.borrow().resting.contains(monitor) {
                continue;
            }
            let candidates = self.volunteers(Candidates::on(&display));
            let is_settled = self
                .with_board(monitor, |board| {
                    board.display == display && board.holds(&candidates)
                })
                .unwrap_or(candidates.tiles.is_empty());
            if !is_settled {
                self.place(display, None, candidates);
            }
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

    /// Without those that fill the screen or that the user let go.
    fn volunteers(&self, mut candidates: Candidates) -> Candidates {
        let order = self.order.borrow();
        candidates.tiles.retain(|tile| {
            tile.state != WindowState::Maximised && !order.floating.contains(&tile.window)
        });
        candidates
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
    fn a_screen_put_back_rests_until_it_is_shared_again() {
        let monitor = MonitorId("one".to_owned());
        let mut order = Order::default();
        order.rest(&monitor);
        order.rest(&monitor);
        assert_eq!(order.resting, std::slice::from_ref(&monitor));
        order.wake(&monitor);
        assert_eq!(order.resting, []);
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
