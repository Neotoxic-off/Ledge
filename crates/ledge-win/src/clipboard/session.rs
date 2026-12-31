//! One opening of the clipboard: read or write its formats, then close it.

use std::{mem, ptr, slice, thread, time::Duration};

use windows::{
    Win32::{
        Foundation::{HANDLE, HGLOBAL},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                OpenClipboard, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
    },
    core::{Owned, w},
};

use crate::{Error, Result, interop::last_error, message_window::MessageWindow};

/// Other programs hold the clipboard for a few milliseconds at a time.
const OPEN_ATTEMPTS: u32 = 20;
const RETRY_DELAY: Duration = Duration::from_millis(10);

/// A clipboard format number. The formats used here are all stored in global memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Format(pub(super) u32);

/// The open clipboard, closed on drop.
pub(super) struct Session {
    /// The clipboard needs an owner window before it accepts data.
    _owner: MessageWindow,
}

impl Session {
    pub(super) fn open() -> Result<Self> {
        let owner = MessageWindow::create(w!("STATIC"))?;
        let mut attempt = 1;
        // SAFETY: the window belongs to this thread and outlives the opening.
        while let Err(error) = unsafe { OpenClipboard(Some(owner.handle())) } {
            if attempt == OPEN_ATTEMPTS {
                return Err(Error::ClipboardBusy(error));
            }
            attempt += 1;
            thread::sleep(RETRY_DELAY);
        }
        Ok(Self { _owner: owner })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: this value proves that the clipboard is open.
        let _closed = unsafe { CloseClipboard() };
    }
}

pub(super) fn clear(_open: &mut Session) -> Result<()> {
    // SAFETY: the session proves that the clipboard is open.
    unsafe { EmptyClipboard() }?;
    Ok(())
}

/// A copy of the data in this format, or `None` when there is none.
pub(super) fn read(_open: &Session, format: Format) -> Result<Option<Vec<u8>>> {
    // SAFETY: only reads the list of formats.
    if unsafe { IsClipboardFormatAvailable(format.0) }.is_err() {
        return Ok(None);
    }
    // SAFETY: the session proves that the clipboard is open.
    let block = HGLOBAL(unsafe { GetClipboardData(format.0) }?.0);
    // SAFETY: the block stays valid while the clipboard is open.
    let size = unsafe { GlobalSize(block) };
    let locked = Lock::acquire(block)?;
    // SAFETY: the block is locked and holds `size` bytes.
    let bytes = unsafe { slice::from_raw_parts(locked.start, size) }.to_vec();
    Ok(Some(bytes))
}

pub(super) fn write(_open: &mut Session, format: Format, bytes: &[u8]) -> Result<()> {
    // SAFETY: allocates a new block.
    let block = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }?;
    // SAFETY: the block was just allocated and nothing else owns it.
    let block = unsafe { Owned::new(block) };
    let locked = Lock::acquire(*block)?;
    // SAFETY: the locked block holds `bytes.len()` bytes and overlaps nothing.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), locked.start, bytes.len()) };
    drop(locked);
    // SAFETY: the clipboard is open and the block is unlocked.
    unsafe { SetClipboardData(format.0, Some(HANDLE(block.0))) }?;
    // The clipboard owns the block from now on.
    mem::forget(block);
    Ok(())
}

/// A global memory block kept at a fixed address.
struct Lock {
    block: HGLOBAL,
    start: *mut u8,
}

impl Lock {
    fn acquire(block: HGLOBAL) -> Result<Self> {
        // SAFETY: a wrong or empty block returns null, checked below.
        let start = unsafe { GlobalLock(block) };
        if start.is_null() {
            return Err(last_error());
        }
        Ok(Self {
            block,
            start: start.cast(),
        })
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the block was locked once by `acquire`.
        let _unlocked = unsafe { GlobalUnlock(self.block) };
    }
}
