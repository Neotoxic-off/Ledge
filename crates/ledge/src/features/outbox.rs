//! What the features ask the application to do.

use std::cell::RefCell;

use super::PanelKind;
use crate::bar::DesktopAction;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    /// The user asked for this panel: it takes the keyboard.
    Open(PanelKind),
    /// Something happened: the panel appears and the user goes on typing elsewhere.
    Show(PanelKind),
    UseDesktops(DesktopAction),
}

/// Requests that wait until the current event is handled.
#[derive(Default)]
pub struct Outbox(RefCell<Vec<Request>>);

impl Outbox {
    pub fn push(&self, request: Request) {
        self.0.borrow_mut().push(request);
    }

    pub fn take(&self) -> Vec<Request> {
        self.0.take()
    }
}
