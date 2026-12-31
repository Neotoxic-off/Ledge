//! The console of the program that started Ledge.

use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

/// Lets this process write to the console it was started from. Returns false when there is none.
#[must_use]
pub fn attach_to_parent() -> bool {
    // SAFETY: takes no pointer.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_ok()
}
