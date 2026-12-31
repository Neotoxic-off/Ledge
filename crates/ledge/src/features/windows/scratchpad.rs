//! Windows put away, which one key shows over the current desktop and hides again.

use anyhow::Context;
use ledge_core::window_rules::cascaded;
use ledge_win::{
    shell_desktops, virtual_desktops,
    windows_list::{self, WindowId, WindowState},
};

use super::{Windows, open_windows, rules::effects_of};
use crate::features::{
    placement::{Display, display_of, displays, to_bounds, to_rect},
    tiling::active_monitor,
};

impl Windows {
    /// Puts the window away, or gives it back to the desktop.
    pub(super) fn put_away_or_back(&self, window: WindowId) -> anyhow::Result<()> {
        if !self.put_away.borrow().has(window) {
            return self.put_away(window);
        }
        let ended = self.put_away.borrow_mut().end(window);
        ended.context("cannot take a window out of the scratchpad")?;
        self.join_tiles_again(window);
        Ok(())
    }

    pub(super) fn put_away(&self, window: WindowId) -> anyhow::Result<()> {
        // Windows cannot unpin a window once it is hidden.
        let unpinned = self.pinned.borrow_mut().end(window);
        unpinned.context("cannot unpin a window")?;
        let active = windows_list::foreground();
        let taken = self.put_away.borrow_mut().take(window);
        taken.context("cannot put a window in the scratchpad")?;
        self.leave_tiles(window);
        if active == Some(window) {
            focus_next_to(&[window]);
        }
        Ok(())
    }

    /// Hides the scratchpad when one of its windows is on the screen, else shows it.
    pub(super) fn toggle_scratchpad(&self) -> anyhow::Result<()> {
        self.put_away.borrow_mut().forget_closed();
        let all: Vec<WindowId> = self.put_away.borrow().windows().collect();
        let open = open_windows();
        let is_here = |window: &WindowId| {
            windows_list::is_shown(*window) && open.iter().any(|one| one.id == *window)
        };
        if !all.iter().any(is_here) {
            return self.show(&all);
        }
        let active = windows_list::foreground();
        for window in all.iter().filter(|window| is_here(window)) {
            // It may have joined the tiles meanwhile.
            self.leave_tiles(*window);
            windows_list::hide(*window).context("cannot hide the scratchpad")?;
        }
        if active.is_some_and(|window| all.contains(&window)) {
            focus_next_to(&all);
        }
        Ok(())
    }

    /// Shows every window, in a cascade in the middle of the active screen.
    fn show(&self, all: &[WindowId]) -> anyhow::Result<()> {
        let displays = displays();
        let display = active_monitor().and_then(|monitor| display_of(&displays, &monitor));
        let (Some(display), Some(front)) = (display, all.last()) else {
            return Ok(());
        };
        for (position, window) in all.iter().enumerate() {
            if let Err(error) = self.show_one(*window, position, display) {
                eprintln!("ledge: a window stays in the scratchpad: {error}");
            }
        }
        windows_list::focus(*front).context("cannot reach the scratchpad")
    }

    fn show_one(
        &self,
        window: WindowId,
        position: usize,
        display: &Display,
    ) -> ledge_win::Result<()> {
        windows_list::unhide(window)?;
        if windows_list::state(window) == WindowState::Minimised {
            windows_list::restore(window)?;
        }
        bring_to_this_desktop(window)?;
        let (area, settings) = (display.screen.work_area, self.preferences.get());
        let current = to_rect(windows_list::visible_bounds(window)?);
        let sized = windows_list::read(window)
            .and_then(|known| effects_of(&known, &settings).place(current, area))
            .unwrap_or(current);
        windows_list::move_to(window, to_bounds(cascaded(sized, area, position)))
    }
}

/// Windows leaves the keyboard with a window that was just hidden: the next one on the screen takes it.
fn focus_next_to(hidden: &[WindowId]) {
    let next = open_windows()
        .into_iter()
        .find(|one| !hidden.contains(&one.id) && one.state != WindowState::Minimised);
    if let Some(window) = next
        && let Err(error) = windows_list::focus(window.id)
    {
        eprintln!("ledge: no window takes the keyboard after a hidden one: {error}");
    }
}

/// Windows opens a hidden window again on the desktop where it was.
fn bring_to_this_desktop(window: WindowId) -> ledge_win::Result<()> {
    let desktops = virtual_desktops::read()?;
    let current = desktops
        .current
        .and_then(|index| desktops.all.get(index))
        .map(|desktop| desktop.id);
    match current {
        // Without a second desktop, Windows says nothing.
        Some(here) if shell_desktops::desktop_of(window)? != here => {
            shell_desktops::send(window, here)
        }
        _ => Ok(()),
    }
}
