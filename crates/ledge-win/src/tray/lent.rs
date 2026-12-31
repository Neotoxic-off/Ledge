//! Memory that a program lends to the owner of the taskbar buttons for the time of one message.
//!
//! `SHAllocShared` makes the handle for one process only: it means nothing in another one, so what is
//! handed on to Explorer has to be lent again.

use std::{ffi::c_void, ptr};

use windows::Win32::{
    Foundation::HANDLE,
    System::Memory::{
        FILE_MAP_READ, MEM_COMMIT, MEMORY_BASIC_INFORMATION, MapViewOfFile, PAGE_EXECUTE_READ,
        PAGE_EXECUTE_READWRITE, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, UnmapViewOfFile,
        VirtualQuery,
    },
    UI::Shell::{SHAllocShared, SHFreeShared, SHLockShared, SHUnlockShared},
};

/// Buttons, words and small pictures: nothing honest is longer.
const LONGEST: usize = 4 << 20;

/// Copies what `handle` lends to this process, up to the end of the memory, which can be longer than
/// what was written. `None` when it lends nothing that can be read.
pub(super) fn read(handle: HANDLE) -> Option<Vec<u8>> {
    if !is_section(handle) {
        return None;
    }
    // SAFETY: the handle names memory that can be shared.
    let view = unsafe { SHLockShared(handle, std::process::id()) };
    if view.is_null() {
        return None;
    }
    let content = readable_length(view).map(|length| {
        let mut copy = vec![0_u8; length];
        // SAFETY: Windows just told that these bytes are mapped and readable, and the view is released
        // only below. The program may still write there, so they are never borrowed, only copied.
        unsafe { ptr::copy_nonoverlapping(view.cast::<u8>(), copy.as_mut_ptr(), length) };
        copy
    });
    // SAFETY: `view` came from `SHLockShared` and is released once.
    let _released = unsafe { SHUnlockShared(view) };
    content
}

/// `SHLockShared` takes a number that is no handle for an address, and crashes on a wrong one.
fn is_section(handle: HANDLE) -> bool {
    // SAFETY: a value that is not a section of this process only makes the call fail.
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        return false;
    }
    // SAFETY: the view was just mapped and nothing uses it.
    let _unmapped = unsafe { UnmapViewOfFile(view) };
    true
}

/// The true end of the memory: a size told by the program could lie.
fn readable_length(view: *const c_void) -> Option<usize> {
    let mut region = MEMORY_BASIC_INFORMATION::default();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: `region` has the size given and outlives the call.
    if unsafe { VirtualQuery(Some(view), &raw mut region, size) } == 0 {
        return None;
    }
    let is_readable = region.State == MEM_COMMIT
        && [
            PAGE_READONLY,
            PAGE_READWRITE,
            PAGE_WRITECOPY,
            PAGE_EXECUTE_READ,
            PAGE_EXECUTE_READWRITE,
        ]
        .contains(&region.Protect);
    let offset = view.addr().checked_sub(region.BaseAddress.addr())?;
    let length = region.RegionSize.checked_sub(offset)?;
    (is_readable && length <= LONGEST).then_some(length)
}

/// A copy lent to another process.
pub(super) struct Lent {
    pub handle: HANDLE,
    process: u32,
}

impl Lent {
    pub fn to(process: u32, content: &[u8]) -> Option<Self> {
        let length = u32::try_from(content.len()).ok()?;
        // SAFETY: `content` has this length and is copied by the call.
        let handle = unsafe { SHAllocShared(Some(content.as_ptr().cast()), length, process) };
        (!handle.is_invalid()).then_some(Self { handle, process })
    }

    /// Only once the other process has answered: it could still read a handle that was reused.
    pub fn take_back(self) {
        // SAFETY: the handle was made for this process, which no longer uses it.
        let _freed = unsafe { SHFreeShared(self.handle, self.process) };
    }
}

/// The text at the start of `content`, up to its first zero.
pub(super) fn text_of(content: &[u8], longest: usize) -> String {
    let units: Vec<u16> = content
        .as_chunks::<2>()
        .0
        .iter()
        .take(longest)
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows lends to its own process an address of the heap, which holds much more than the content.
    /// What another process lends is a section: that is checked with two programs, not here.
    #[test]
    fn a_number_that_is_no_section_is_never_followed() {
        assert_eq!(read(HANDLE(ptr::without_provenance_mut(123_456))), None);
        assert_eq!(read(HANDLE(ptr::null_mut())), None);
        let lent = Lent::to(std::process::id(), b"3 new");
        assert_eq!(lent.as_ref().and_then(|lent| read(lent.handle)), None);
        if let Some(lent) = lent {
            lent.take_back();
        }
    }

    #[test]
    fn a_text_is_cut_and_may_have_no_end() {
        let content: Vec<u8> = "abcdef".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(text_of(&content, 3), "abc");
        assert_eq!(text_of(&content[..5], 128), "ab");
        assert_eq!(text_of(&[], 128), "");
    }
}
