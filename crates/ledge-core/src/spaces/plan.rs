//! Matching of the saved windows with the open ones.

use super::{SavedWindow, Target};
use crate::identity::{AppId, WindowHandle};

/// A window that is open now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWindow {
    pub handle: WindowHandle,
    pub app: AppId,
    pub title: String,
}

/// What to do for one saved window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    /// Move this open window.
    Reuse(WindowHandle),
    Launch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    SameTitle,
    SameApp,
}

/// One action per saved window, in the same order. Each open window is used once: first the ones with the same title,
/// then any other window of the same app. A web page is reused only when its title is the same, because the address of
/// an open tab is unknown.
#[must_use]
pub fn plan(saved: &[SavedWindow], open: &[OpenWindow]) -> Vec<WindowAction> {
    let mut free: Vec<&OpenWindow> = open.iter().collect();
    let mut actions = vec![WindowAction::Launch; saved.len()];
    for pass in [Pass::SameTitle, Pass::SameApp] {
        for (window, action) in saved.iter().zip(&mut actions) {
            if *action != WindowAction::Launch {
                continue;
            }
            let found = free
                .iter()
                .position(|candidate| matches(window, candidate, pass));
            if let Some(index) = found {
                *action = WindowAction::Reuse(free.remove(index).handle);
            }
        }
    }
    actions
}

fn matches(saved: &SavedWindow, open: &OpenWindow, pass: Pass) -> bool {
    let has_same_title = !saved.title.is_empty() && saved.title == open.title;
    match (&saved.target, pass) {
        (Target::App { id, .. }, Pass::SameTitle) => has_same_title && id.is_same_app(&open.app),
        (Target::App { id, .. }, Pass::SameApp) => id.is_same_app(&open.app),
        (Target::WebPage { .. }, Pass::SameTitle) => has_same_title,
        (Target::WebPage { .. }, Pass::SameApp) => false,
    }
}
