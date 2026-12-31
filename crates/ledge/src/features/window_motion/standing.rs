//! What is known of a window while it does not fly.

use std::time::{Duration, Instant};

use ledge_win::{
    surface::Bounds,
    window_flight::StillWindow,
    windows_list::{self, WindowId, WindowState},
};

/// Windows may still be playing its own animation before this.
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Default)]
enum Stance {
    /// Minimised or flying.
    #[default]
    Away,
    OnScreen(Instant),
    /// Windows no longer animates it: Ledge will, when anything minimises it.
    Still(StillWindow),
    /// Windows keeps it from being changed, and animates it.
    Refused,
}

#[derive(Default)]
pub struct Standing {
    /// Where the window was last seen.
    place: Option<Bounds>,
    stance: Stance,
}

impl Standing {
    pub const fn place(&self) -> Option<Bounds> {
        self.place
    }

    /// Looks at the window again.
    pub fn follow(&mut self, window: WindowId) {
        if windows_list::state(window) == WindowState::Minimised {
            self.stance = Stance::Away;
            return;
        }
        self.place = windows_list::visible_bounds(window).ok().or(self.place);
        match self.stance {
            Stance::Away => self.stance = Stance::OnScreen(Instant::now()),
            Stance::OnScreen(since) if since.elapsed() >= SETTLED => {
                self.stance = StillWindow::hold(window).map_or(Stance::Refused, Stance::Still);
            }
            Stance::OnScreen(_) | Stance::Still(_) | Stance::Refused => {}
        }
    }

    /// The hold on the animation of Windows, for a flight. `None` when Windows plays its own.
    pub fn leave(&mut self) -> Option<StillWindow> {
        match std::mem::take(&mut self.stance) {
            Stance::Still(still) => Some(still),
            Stance::Away | Stance::OnScreen(_) | Stance::Refused => None,
        }
    }
}
