//! Keeps the hidden window in front of Explorer's, and gives way to another bar.

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{
        HWND_BOTTOM, HWND_BROADCAST, HWND_TOPMOST, IsWindow, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SendNotifyMessageW, SetWindowPos,
    },
};

use super::{TrayPresence, host::Shared, sign};
use crate::{
    taskbar::{self, Receiver},
    windows_list::WindowId,
};

/// Marks our own `TaskbarCreated`, which must not look like a new Explorer.
const ANNOUNCEMENT: WPARAM = WPARAM(0x4C45);

/// Checks the place of `window` and forgets the icons and signs of dead programs.
pub(super) fn attend(window: HWND, shared: &Shared) {
    let receivers = taskbar::receivers();
    let now = if receivers.contains(&Receiver::OtherBar) {
        TrayPresence::OtherBar
    } else {
        TrayPresence::Listening
    };
    let is_first = receivers.first() == Some(&Receiver::Ledge);
    match now {
        // Behind everything, so that the other bar receives the icons as if Ledge was not there.
        TrayPresence::OtherBar if is_first => move_to(window, HWND_BOTTOM),
        TrayPresence::Listening if !is_first => move_to(window, HWND_TOPMOST),
        _ => {}
    }
    let mut state = shared.lock();
    let before = std::mem::replace(&mut state.presence, now);
    let is_kept = |owner| now == TrayPresence::Listening && is_alive(owner);
    let has_dropped = state.table.retain_owners(is_kept) | sign::retain(&mut state.signs, is_kept);
    drop(state);
    if has_dropped || before != now {
        (shared.on_change)();
    }
}

fn move_to(window: HWND, place: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: the window belongs to this thread.
    let moved = unsafe { SetWindowPos(window, Some(place), 0, 0, 0, 0, flags) };
    if let Err(error) = moved {
        eprintln!("ledge: cannot receive the tray icons: {error}");
    }
}

/// Asks every program to send its icon again, as Explorer does when it starts.
pub(super) fn announce(taskbar_created: u32) {
    // SAFETY: the message carries no pointer.
    let sent =
        unsafe { SendNotifyMessageW(HWND_BROADCAST, taskbar_created, ANNOUNCEMENT, LPARAM(0)) };
    if let Err(error) = sent {
        eprintln!("ledge: cannot ask for the tray icons: {error}");
    }
}

/// True for the message that asks programs to send their icon again, when Ledge sent it.
pub(crate) const fn is_own_announcement(wparam: WPARAM) -> bool {
    wparam.0 == ANNOUNCEMENT.0
}

pub(super) fn is_alive(owner: WindowId) -> bool {
    // SAFETY: accepts any handle and only reads.
    unsafe { IsWindow(Some(owner.handle())) }.as_bool()
}
