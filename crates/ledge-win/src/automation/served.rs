//! The nodes of one window, shared by the UI thread and the threads of the clients.

use std::sync::{Mutex, MutexGuard, PoisonError};

use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::{
            Accessibility::{UIA_E_ELEMENTNOTAVAILABLE, UIA_E_ELEMENTNOTENABLED},
            WindowsAndMessaging::GetWindowRect,
        },
    },
    core::{Error, HRESULT, Result},
};

use super::{
    changes::{Change, changes},
    inbox,
    node::{Node, NodeId, Tree},
};

pub(super) struct Served {
    /// A window handle, as a number that any thread may hold.
    window: isize,
    /// `None` once the window has closed.
    tree: Mutex<Option<Tree>>,
}

impl Served {
    pub(super) const fn new(window: isize) -> Self {
        Self {
            window,
            tree: Mutex::new(Some(Tree::empty())),
        }
    }

    pub(super) const fn window(&self) -> HWND {
        HWND(std::ptr::with_exposed_provenance_mut(
            self.window.cast_unsigned(),
        ))
    }

    /// Where the window is on the screen.
    pub(super) fn place(&self) -> Result<RECT> {
        let mut place = RECT::default();
        // SAFETY: `place` outlives the call; a closed window only makes it fail.
        unsafe { GetWindowRect(self.window(), &raw mut place) }?;
        Ok(place)
    }

    /// Returns what clients must be told.
    pub(super) fn replace(&self, tree: Tree) -> Vec<Change> {
        let mut current = self.lock();
        let found = current
            .as_ref()
            .map(|old| changes(old, &tree))
            .unwrap_or_default();
        *current = Some(tree);
        found
    }

    pub(super) fn close(&self) {
        *self.lock() = None;
    }

    pub(super) fn focus_change(&self) -> Option<Change> {
        self.lock().as_ref()?.focus.map(Change::Focus)
    }

    /// Reads the nodes. The lock is free again before the result is used.
    pub(super) fn read<T>(&self, read: impl FnOnce(&Tree) -> T) -> Result<T> {
        self.lock().as_ref().map(read).ok_or_else(gone)
    }

    /// Reads one node, which may have left the surface since the client found it.
    pub(super) fn read_node<T>(&self, id: NodeId, read: impl FnOnce(&Node) -> T) -> Result<T> {
        self.read(|tree| tree.node(id).map(read))?.ok_or_else(gone)
    }

    /// Fails for a node that has gone or that cannot be used now.
    pub(super) fn check_usable(&self, id: NodeId) -> Result<()> {
        if self.read_node(id, |node| node.is_enabled)? {
            Ok(())
        } else {
            Err(failure(UIA_E_ELEMENTNOTENABLED))
        }
    }

    /// A window that has just closed asks for nothing.
    pub(super) fn ask_for_nodes(&self) {
        let _is_asked = inbox::post(self.window(), inbox::Assist::Listen);
    }

    fn lock(&self) -> MutexGuard<'_, Option<Tree>> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn gone() -> Error {
    failure(UIA_E_ELEMENTNOTAVAILABLE)
}

/// The error codes of UI Automation are declared as plain numbers.
pub(super) fn failure(code: u32) -> Error {
    Error::from_hresult(HRESULT(code.cast_signed()))
}
