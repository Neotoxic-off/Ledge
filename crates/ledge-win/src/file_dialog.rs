//! Lets the user choose a file.

use std::{path::PathBuf, thread};

use windows::{
    Win32::{
        Foundation::ERROR_CANCELLED,
        UI::Shell::{FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
    },
    core::{HSTRING, init_sta},
};

use crate::{
    Error, Result,
    interop::{create_object, take_string},
};

/// Shows the file dialog of Windows and waits for the answer: call it from a worker thread.
/// `None` when the user gives up.
///
/// # Errors
/// Fails when Windows cannot show the dialog.
pub fn pick_file(title: &str) -> Result<Option<PathBuf>> {
    // The dialog needs a single-threaded apartment, whatever the caller uses.
    thread::scope(|scope| {
        scope
            .spawn(|| show(title))
            .join()
            .unwrap_or(Err(Error::ThreadStopped("file dialog")))
    })
}

fn show(title: &str) -> Result<Option<PathBuf>> {
    let _apartment = init_sta()?;
    let dialog: IFileOpenDialog = create_object(&FileOpenDialog)?;
    // SAFETY: the dialog is live and used by this thread only, like in the calls below.
    unsafe { dialog.SetOptions(FOS_FORCEFILESYSTEM) }?;
    // SAFETY: the title is null-terminated and outlives the call.
    unsafe { dialog.SetTitle(&HSTRING::from(title)) }?;
    // SAFETY: the dialog may have no owner.
    match unsafe { dialog.Show(None) } {
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
        shown => shown?,
    }
    // SAFETY: the user confirmed, so there is a result.
    let item = unsafe { dialog.GetResult() }?;
    // SAFETY: the item is live; Windows allocates the text for the caller.
    let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }?;
    Ok(Some(PathBuf::from(take_string(path))))
}
