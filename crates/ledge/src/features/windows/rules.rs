//! Applies the rules of the user to the windows that open.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use ledge_core::{
    settings::Settings,
    window_rules::{Effects, Sharing, is_wanted},
};
use ledge_win::windows_list::{self, WindowId, WindowInfo};

use super::{Windows, display_named, display_under};
use crate::features::placement::{Display, icon_source, title_of, to_bounds, to_rect};

/// How long a new window may take to show its real title.
const NAMING: Duration = Duration::from_secs(2);

/// The windows that opened a moment ago, and those that the rules leave alone from now on.
#[derive(Default)]
pub struct Arrivals {
    settled: HashSet<WindowId>,
    new: Vec<(WindowId, Instant)>,
}

impl Arrivals {
    /// The rules are only for the windows that open after `open`.
    pub fn after(open: Vec<WindowId>) -> Self {
        Self {
            settled: open.into_iter().collect(),
            new: Vec::new(),
        }
    }

    pub fn has_new(&self) -> bool {
        !self.new.is_empty()
    }

    pub fn retain(&mut self, is_open: impl Fn(&WindowId) -> bool) {
        self.settled.retain(&is_open);
        self.new.retain(|(window, _)| is_open(window));
    }

    /// Whether a rule that is `ready` for this window must act now. It does so once.
    fn takes(&mut self, window: WindowId, ready: Ready, now: Instant) -> bool {
        if self.settled.contains(&window) {
            return false;
        }
        let known = self.new.iter().position(|(other, _)| *other == window);
        let is_late = known.is_some_and(|index| now > self.new[index].1 + NAMING);
        if ready == Ready::Yes || is_late {
            self.new.retain(|(other, _)| *other != window);
            self.settled.insert(window);
        } else if known.is_none() {
            self.new.push((window, now));
        }
        ready == Ready::Yes && !is_late
    }
}

/// Whether a rule fits the title that a window has now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ready {
    Yes,
    No,
}

impl Windows {
    /// Applies the rules once to each window that has just opened.
    pub(super) fn receive(&self, windows: &[WindowInfo], settings: &Settings) {
        for window in windows {
            let effects = effects_of(window, settings);
            let ready = if effects == Effects::default() {
                Ready::No
            } else {
                Ready::Yes
            };
            let is_taken = self
                .arrivals
                .borrow_mut()
                .takes(window.id, ready, Instant::now());
            if is_taken && let Err(error) = self.apply(window, &effects) {
                eprintln!("ledge: a rule cannot be applied to a window: {error:#}");
            }
        }
    }

    fn apply(&self, window: &WindowInfo, effects: &Effects) -> anyhow::Result<()> {
        if is_wanted(effects.scratchpad) {
            return self.put_away(window.id);
        }
        // One that is always in front by itself needs no pin, and the rest of the rule still counts.
        if is_wanted(effects.pin)
            && let Err(error) = self.pin(window.id)
        {
            eprintln!("ledge: {error:#}");
        }
        if let Some(display) = target(window, effects)
            && (effects.sharing() != Some(Sharing::Tile) || effects.monitor.is_some())
        {
            let current = to_rect(windows_list::visible_bounds(window.id)?);
            if let Some(place) = effects.place(current, display.screen.work_area) {
                // At once: the tiles must find the window on its new screen.
                windows_list::move_to(window.id, to_bounds(place))?;
            }
        }
        match effects.desktop {
            Some(number) => self.send(window.id, number).map(drop),
            None => Ok(()),
        }
    }
}

/// What every rule for this window asks.
pub(super) fn effects_of(window: &WindowInfo, settings: &Settings) -> Effects {
    icon_source(window).map_or_else(Effects::default, |app| {
        Effects::of(&settings.window_rules, &app, &title_of(window))
    })
}

/// The screen of the rule. When that one is off, the window stays on its own.
fn target(window: &WindowInfo, effects: &Effects) -> Option<Display> {
    let of_rule = effects
        .monitor
        .as_ref()
        .and_then(|monitor| display_named(&monitor.0));
    of_rule.or_else(|| display_under(window))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: WindowId = WindowId::from_number(1);
    const NEW: WindowId = WindowId::from_number(2);

    #[test]
    fn a_rule_acts_once_on_a_window_that_opens() {
        let now = Instant::now();
        let mut arrivals = Arrivals::after(vec![OLD]);
        assert!(!arrivals.takes(OLD, Ready::Yes, now));
        assert!(arrivals.takes(NEW, Ready::Yes, now));
        assert!(!arrivals.takes(NEW, Ready::Yes, now));
    }

    #[test]
    fn a_title_may_come_a_little_late() {
        let now = Instant::now();
        let mut arrivals = Arrivals::default();
        assert!(!arrivals.takes(NEW, Ready::No, now));
        assert!(arrivals.has_new());
        assert!(arrivals.takes(NEW, Ready::Yes, now + NAMING));
        assert!(!arrivals.has_new());
    }

    #[test]
    fn a_title_that_changes_later_moves_nothing() {
        let now = Instant::now();
        let mut arrivals = Arrivals::default();
        arrivals.takes(NEW, Ready::No, now);
        let later = now + NAMING + Duration::from_millis(1);
        assert!(!arrivals.takes(NEW, Ready::Yes, later));
        assert!(!arrivals.has_new());
    }
}
