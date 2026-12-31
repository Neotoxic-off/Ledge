//! The identity of a file or a folder in the shell.

use std::ffi::c_void;

use windows::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{Common::ITEMIDLIST, FOLDERID_Desktop, SHGetKnownFolderIDList},
};

use crate::Result;

/// An absolute item identifier list, freed on drop.
pub(super) struct ItemId(*mut ITEMIDLIST);

impl ItemId {
    /// # Safety
    /// `list` was allocated by the shell for the caller, and nothing else frees it.
    pub(super) unsafe fn from_shell(list: *mut ITEMIDLIST) -> Self {
        Self(list)
    }

    /// The folder that holds the files of the desktop.
    pub(super) fn desktop_folder() -> Result<Self> {
        // SAFETY: the identifier is static, and the caller owns the returned list.
        Ok(Self(unsafe {
            SHGetKnownFolderIDList(&FOLDERID_Desktop, 0, None)
        }?))
    }

    pub(super) fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0
    }

    /// True for the desktop, the root of every other item.
    pub(super) fn is_root(&self) -> bool {
        // SAFETY: a list always starts with the size of its first part, zero at the end.
        unsafe { self.0.as_ref() }.is_none_or(|list| list.mkid.cb == 0)
    }
}

impl Drop for ItemId {
    fn drop(&mut self) {
        // SAFETY: the list was allocated by the shell for us and is freed only here.
        unsafe { CoTaskMemFree(Some(self.0.cast::<c_void>())) };
    }
}
