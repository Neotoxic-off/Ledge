//! What programs show on their taskbar button: how far they are, and a small icon.

use std::{collections::HashMap, sync::Arc};

use crate::{apps::Icon, windows_list::WindowId};

/// `ITaskbarList3` sends the part that is done as a share of this.
const FULL: usize = 0xFFFE;
const BUSY: usize = 0x1;
const NORMAL: usize = 0x2;
const FAILED: usize = 0x4;
const PAUSED: usize = 0x8;
/// No desktop has so many windows at work: more can only be a program that floods the taskbar.
const MAX_WINDOWS: usize = 256;

/// From the least to the most important to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProgressState {
    /// The program does not know how much is left.
    Busy,
    Normal,
    Paused,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppProgress {
    pub state: ProgressState,
    /// From 0 to 100.
    pub percent: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppSign {
    pub progress: Option<AppProgress>,
    pub badge: Option<Icon>,
    /// What the badge means. Written by another program: clean it before showing it.
    pub meaning: String,
}

/// The signs of each window. Shared, because it is read far more often than it changes.
pub type AppSigns = Arc<HashMap<WindowId, AppSign>>;

/// One thing that a program asked of its button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Request {
    /// The done part, as sent.
    Value(usize),
    /// `TBPFLAG` bits, as sent.
    State(usize),
    Badge(Option<Icon>),
    Meaning(String),
}

/// Returns true when there is something new to show.
pub(super) fn apply(signs: &mut AppSigns, window: WindowId, request: Request) -> bool {
    let known = signs.get(&window);
    if known.is_none() && signs.len() >= MAX_WINDOWS {
        return false;
    }
    let before = known.cloned().unwrap_or_default();
    let after = before.clone().with(request);
    if after == before {
        return false;
    }
    let signs = Arc::make_mut(signs);
    if after == AppSign::default() {
        signs.remove(&window);
    } else {
        signs.insert(window, after);
    }
    true
}

/// Drops the signs of the windows that closed. Returns true when there was one.
pub(super) fn retain(signs: &mut AppSigns, is_kept: impl Fn(WindowId) -> bool) -> bool {
    if signs.keys().all(|window| is_kept(*window)) {
        return false;
    }
    Arc::make_mut(signs).retain(|window, _| is_kept(*window));
    true
}

impl AppSign {
    fn with(self, request: Request) -> Self {
        match request {
            Request::Value(done) => Self {
                progress: Some(AppProgress {
                    state: match self.progress.map(|progress| progress.state) {
                        // An amount ends a progress without one.
                        None | Some(ProgressState::Busy) => ProgressState::Normal,
                        Some(state) => state,
                    },
                    percent: percent_of(done),
                }),
                ..self
            },
            Request::State(flags) => Self {
                progress: state_of(flags).map(|state| AppProgress {
                    state,
                    percent: self.progress.map_or(0, |progress| progress.percent),
                }),
                ..self
            },
            // The words belong to the icon and leave with it.
            Request::Badge(None) => Self {
                progress: self.progress,
                ..Self::default()
            },
            Request::Badge(badge) => Self { badge, ..self },
            Request::Meaning(meaning) => Self { meaning, ..self },
        }
    }
}

fn percent_of(done: usize) -> u8 {
    u8::try_from(done.min(FULL) * 100 / FULL).unwrap_or(100)
}

/// `None` takes the progress away.
fn state_of(flags: usize) -> Option<ProgressState> {
    [
        (FAILED, ProgressState::Failed),
        (PAUSED, ProgressState::Paused),
        (NORMAL, ProgressState::Normal),
        (BUSY, ProgressState::Busy),
    ]
    .into_iter()
    .find(|(flag, _)| flags & flag != 0)
    .map(|(_, state)| state)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: WindowId = WindowId::from_number(7);

    fn icon(shade: u8) -> Icon {
        Icon {
            width: 1,
            height: 1,
            pixels: vec![shade; 4],
        }
    }

    fn progress(signs: &AppSigns) -> Option<(ProgressState, u8)> {
        let progress = signs.get(&WINDOW)?.progress?;
        Some((progress.state, progress.percent))
    }

    #[test]
    fn an_amount_shows_a_normal_progress_and_keeps_a_pause() {
        let mut signs = AppSigns::default();
        assert!(apply(&mut signs, WINDOW, Request::State(BUSY)));
        assert_eq!(progress(&signs), Some((ProgressState::Busy, 0)));
        assert!(apply(&mut signs, WINDOW, Request::Value(FULL / 2)));
        assert_eq!(progress(&signs), Some((ProgressState::Normal, 50)));
        assert!(apply(&mut signs, WINDOW, Request::State(PAUSED)));
        assert!(apply(&mut signs, WINDOW, Request::Value(usize::MAX)));
        assert_eq!(progress(&signs), Some((ProgressState::Paused, 100)));
        assert!(apply(&mut signs, WINDOW, Request::State(0)));
        assert!(signs.is_empty());
    }

    #[test]
    fn a_step_too_small_to_be_seen_is_not_news() {
        let mut signs = AppSigns::default();
        assert!(apply(&mut signs, WINDOW, Request::Value(FULL / 2)));
        assert!(!apply(&mut signs, WINDOW, Request::Value(FULL / 2 + 1)));
    }

    #[test]
    fn a_badge_leaves_with_its_words() {
        let mut signs = AppSigns::default();
        assert!(apply(&mut signs, WINDOW, Request::Badge(Some(icon(1)))));
        assert!(!apply(&mut signs, WINDOW, Request::Badge(Some(icon(1)))));
        assert!(apply(
            &mut signs,
            WINDOW,
            Request::Meaning("2 messages".to_owned())
        ));
        assert!(apply(&mut signs, WINDOW, Request::Badge(None)));
        assert!(signs.is_empty());
    }

    #[test]
    fn a_reader_keeps_what_it_read() {
        let mut signs = AppSigns::default();
        apply(&mut signs, WINDOW, Request::Value(FULL));
        let read = Arc::clone(&signs);
        apply(&mut signs, WINDOW, Request::State(FAILED));
        assert!(!Arc::ptr_eq(&read, &signs));
        assert_eq!(progress(&read), Some((ProgressState::Normal, 100)));
    }

    #[test]
    fn closed_windows_are_forgotten_and_a_flood_is_stopped() {
        let mut signs = AppSigns::default();
        for number in 0..400 {
            apply(
                &mut signs,
                WindowId::from_number(number),
                Request::Value(FULL),
            );
        }
        assert_eq!(signs.len(), MAX_WINDOWS);
        assert!(retain(&mut signs, |window| window == WINDOW));
        assert_eq!(signs.len(), 1);
        assert!(!retain(&mut signs, |_| true));
    }
}
