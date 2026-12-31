//! A window over the whole screen, or as large as the gaps allow, and back.

use std::time::{Duration, Instant};

use ledge_core::geometry::Rect;
use ledge_win::{
    monitors,
    windows_list::{self, WindowId, WindowInfo, WindowState},
};

use super::{Windows, display_under};
use crate::features::{
    placement::{Display, to_rect},
    tiling::{Move, scaled},
};

/// How long a window may take to arrive.
const TRAVEL: Duration = Duration::from_secs(1);
/// A terminal rounds its size to whole letters.
const ROUNDING: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filling {
    /// The whole screen, over the bar.
    Screen,
    /// What the bar leaves, with the gap of the tiles around it.
    Area,
}

pub struct Filled {
    pub window: WindowId,
    filling: Filling,
    place: Rect,
    since: Instant,
    /// Where it goes back when it does not share the screen.
    former: Rect,
    former_state: WindowState,
}

impl Filled {
    /// True once the user or the program gave the window another place.
    fn has_left(&self) -> bool {
        self.since.elapsed() > TRAVEL
            && !windows_list::visible_bounds(self.window)
                .is_ok_and(|now| is_near(to_rect(now), self.place))
    }
}

impl Windows {
    /// Fills the screen with the window, or puts it back when it already does.
    pub(super) fn fill(&self, window: &WindowInfo, filling: Filling) -> anyhow::Result<()> {
        self.forget_moved();
        let known = {
            let mut filled = self.filled.borrow_mut();
            let index = filled.iter().position(|one| one.window == window.id);
            index.map(|index| filled.swap_remove(index))
        };
        if let Some(known) = known.as_ref().filter(|known| known.filling == filling) {
            self.put_back(known);
            return Ok(());
        }
        let Some(display) = display_under(window) else {
            return Ok(());
        };
        let place = self.area_for(filling, &display)?;
        let (former, former_state) = if let Some(known) = known {
            (known.former, known.former_state)
        } else {
            self.tiling.cover(window.id);
            let former = windows_list::normal_bounds(window.id)?;
            (to_rect(former), window.state)
        };
        self.bring(window.id, place, WindowState::Normal);
        self.filled.borrow_mut().push(Filled {
            window: window.id,
            filling,
            place,
            since: Instant::now(),
            former,
            former_state,
        });
        Ok(())
    }

    fn area_for(&self, filling: Filling, display: &Display) -> anyhow::Result<Rect> {
        Ok(match filling {
            Filling::Screen => {
                let screens = monitors::workspaces()?;
                let screen = screens
                    .into_iter()
                    .find(|one| one.monitor.name == display.screen.monitor.0);
                screen.map_or(display.screen.work_area, |one| to_rect(one.monitor.bounds))
            }
            Filling::Area => {
                let gap = scaled(self.preferences.get().tiling_gaps.outer, display.scale);
                inset(display.screen.work_area, gap.0)
            }
        })
    }

    fn put_back(&self, filled: &Filled) {
        if !self.tiling.uncover(filled.window) {
            self.bring(filled.window, filled.former, filled.former_state);
        }
    }

    pub(super) fn bring(&self, window: WindowId, place: Rect, state: WindowState) {
        let wanted = Move {
            window,
            place,
            state,
        };
        let motion = self.preferences.get().look.motion;
        self.tiling.bring(wanted, motion);
    }

    /// A window that the user moved since is an ordinary one again.
    pub(super) fn forget_moved(&self) {
        let mut filled = self.filled.borrow_mut();
        for left in filled.extract_if(.., |one| one.has_left()) {
            self.tiling.uncover(left.window);
        }
    }
}

fn inset(area: Rect, gap: i32) -> Rect {
    Rect::new(
        area.x + gap,
        area.y + gap,
        area.width - 2 * gap,
        area.height - 2 * gap,
    )
}

fn is_near(one: Rect, other: Rect) -> bool {
    let is_close = |left: i32, right: i32| left.abs_diff(right) <= ROUNDING;
    is_close(one.x, other.x)
        && is_close(one.y, other.y)
        && is_close(one.width, other.width)
        && is_close(one.height, other.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_is_on_every_side() {
        let area = inset(Rect::new(10, 40, 1000, 600), 8);
        assert_eq!(area, Rect::new(18, 48, 984, 584));
    }

    #[test]
    fn a_window_that_rounds_its_size_has_not_left() {
        let place = Rect::new(0, 0, 1000, 600);
        assert!(is_near(Rect::new(0, 0, 990, 580), place));
        assert!(!is_near(Rect::new(100, 0, 1000, 600), place));
    }
}
