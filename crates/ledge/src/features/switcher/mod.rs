//! Alt+Tab: choose a window while Alt is held.

mod board;
mod card;
mod layout;
mod wheel;

use std::{rc::Rc, sync::mpsc::Receiver, time::Duration};

use ledge_core::{
    settings::{AltTabStyle, Look},
    spring::Motion,
};
use ledge_win::{
    Result, ease_of_access,
    keyboard::{Direction, is_alt_held},
    shell::Waker,
    surface::{Compositor, Input, SurfaceId},
    windows_list::{self, WindowId, WindowInfo},
};

use super::placement::AppIcons;
use crate::{
    panel::allowed_motion,
    preferences::Preferences,
    shortcuts::SwitchKey,
    worker::{Reporter, Wake, Worker, wait},
};
use board::{Answer, Board};

/// A quick tap changes window without showing anything.
const DELAY: Duration = Duration::from_millis(60);

/// One use of Alt+Tab, from the first Tab to the release of Alt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Turn(u32);

struct Choosing {
    turn: Turn,
    /// From front to back.
    windows: Vec<WindowInfo>,
    selected: usize,
    /// `None` until the delay has passed.
    board: Option<Board>,
}

pub struct Switcher {
    preferences: Rc<Preferences>,
    icons: Rc<AppIcons>,
    delay: Worker<Turn, Turn>,
    last: Turn,
    choosing: Option<Choosing>,
}

impl Switcher {
    pub fn start(waker: Waker, preferences: Rc<Preferences>, icons: Rc<AppIcons>) -> Self {
        Self {
            preferences,
            icons,
            delay: Worker::start("switcher delay", waker, announce),
            last: Turn(0),
            choosing: None,
        }
    }

    pub fn press(&mut self, key: SwitchKey) -> Result<()> {
        match key {
            SwitchKey::Step(direction) if self.choosing.is_none() => self.begin(direction),
            SwitchKey::Step(direction) => self.step(direction),
            SwitchKey::Done => self.finish(),
            SwitchKey::Cancelled => {
                self.choosing = None;
                Ok(())
            }
        }
    }

    /// Shows the switcher once the delay has passed, and the icons as they come.
    pub fn poll(&mut self, compositor: &Compositor) -> Result<()> {
        let due = self.delay.updates().last();
        let Some(choosing) = &mut self.choosing else {
            return Ok(());
        };
        if choosing.board.is_none() && due == Some(choosing.turn) {
            let motion = motion_of(&self.preferences)?;
            let windows = (choosing.windows.as_slice(), choosing.selected);
            choosing.board = Board::open(compositor, windows, motion)?;
            self.draw()
        } else if choosing
            .board
            .as_ref()
            .is_some_and(|board| board.is_outdated(&self.icons))
        {
            self.draw()
        } else {
            Ok(())
        }
    }

    /// Turns the carousel. Returns true while another frame is needed.
    pub fn animate(&mut self) -> Result<bool> {
        let board = self
            .choosing
            .as_mut()
            .and_then(|choosing| choosing.board.as_mut());
        let has_moved = board.is_some_and(Board::has_moved);
        if has_moved {
            self.draw()?;
        }
        Ok(has_moved)
    }

    /// Returns true when the input was for the switcher.
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> Result<bool> {
        let board = self
            .choosing
            .as_mut()
            .and_then(|choosing| choosing.board.as_mut())
            .filter(|board| board.id() == surface);
        let Some(board) = board else {
            return Ok(false);
        };
        match board.handle(input) {
            Answer::Nothing => {}
            Answer::Redraw => self.draw()?,
            Answer::Step(direction) => self.step(direction)?,
            Answer::Select(window) => {
                self.select(window);
                self.draw()?;
            }
            Answer::Choose(window) => {
                self.select(window);
                self.finish()?;
            }
        }
        Ok(true)
    }

    /// Closes a switcher whose release of Alt went to a program above Ledge.
    pub fn keep_alive(&mut self) {
        if self.choosing.is_some() && !is_alt_held() {
            self.choosing = None;
        }
    }

    fn begin(&mut self, direction: Direction) -> Result<()> {
        let windows = windows_list::list()?;
        if windows.is_empty() {
            return Ok(());
        }
        let front = windows_list::foreground();
        self.last = Turn(self.last.0.wrapping_add(1));
        // Without the timer the windows still change, unseen.
        let _is_timed = self.delay.send(self.last);
        self.choosing = Some(Choosing {
            turn: self.last,
            selected: first_choice(&windows, front, direction),
            windows,
            board: None,
        });
        Ok(())
    }

    fn step(&mut self, direction: Direction) -> Result<()> {
        if let Some(choosing) = &mut self.choosing {
            let count = choosing.windows.len();
            choosing.selected = next(choosing.selected, count, direction);
        }
        self.draw()
    }

    fn select(&mut self, window: usize) {
        if let Some(choosing) = &mut self.choosing {
            choosing.selected = window;
        }
    }

    fn finish(&mut self) -> Result<()> {
        let Some(choosing) = self.choosing.take() else {
            return Ok(());
        };
        match choosing.windows.get(choosing.selected) {
            Some(window) => windows_list::focus(window.id),
            None => Ok(()),
        }
    }

    fn draw(&mut self) -> Result<()> {
        let Some(choosing) = &mut self.choosing else {
            return Ok(());
        };
        let Some(board) = &mut choosing.board else {
            return Ok(());
        };
        let settings = self.preferences.get();
        let look: &Look = &settings.look;
        board.draw(
            (&choosing.windows, choosing.selected),
            (settings.alt_tab, look),
            &self.icons,
        )
    }
}

/// Only the carousel moves.
fn motion_of(preferences: &Preferences) -> Result<Motion> {
    let settings = preferences.get();
    match settings.alt_tab {
        AltTabStyle::Carousel => Ok(allowed_motion(
            settings.look.motion,
            ease_of_access::read()?,
        )),
        _ => Ok(Motion::Off),
    }
}

/// Reports each turn after the delay, unless a newer one started.
fn announce(turns: &Receiver<Turn>, reporter: &Reporter<Turn>) {
    let mut waiting = None;
    loop {
        match wait(turns, waiting.map(|_| DELAY)) {
            Wake::Request(turn) => waiting = Some(turn),
            Wake::Timeout => {
                if waiting.take().is_some_and(|turn| !reporter.report(turn)) {
                    return;
                }
            }
            Wake::Closed => return,
        }
    }
}

/// The window behind the current one, or the last one.
fn first_choice(windows: &[WindowInfo], front: Option<WindowId>, direction: Direction) -> usize {
    let is_front_listed = windows.first().map(|window| window.id) == front;
    match direction {
        Direction::Forward if !is_front_listed => 0,
        _ => next(0, windows.len(), direction),
    }
}

/// Goes round the list.
const fn next(selected: usize, count: usize, direction: Direction) -> usize {
    match direction {
        Direction::Forward if selected + 1 < count => selected + 1,
        Direction::Forward => 0,
        Direction::Backward if selected > 0 => selected - 1,
        Direction::Backward => count.saturating_sub(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_goes_round() {
        assert_eq!(next(0, 3, Direction::Forward), 1);
        assert_eq!(next(2, 3, Direction::Forward), 0);
        assert_eq!(next(0, 3, Direction::Backward), 2);
        assert_eq!(next(0, 1, Direction::Forward), 0);
    }
}
