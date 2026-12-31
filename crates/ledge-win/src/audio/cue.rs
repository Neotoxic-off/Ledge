//! The sounds that Windows already has for alarms and reminders.

use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_LOOP, SND_SYSTEM},
    core::{PCWSTR, w},
};

use crate::{Result, interop::last_error};

/// A sound of the user's sound scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// Repeats until [`stop_cue`].
    Alarm,
    /// Plays once.
    Reminder,
}

/// Starts a sound and returns at once. It replaces the one that is playing.
///
/// # Errors
/// Fails when Windows cannot play sounds.
pub fn play_cue(cue: Cue) -> Result<()> {
    let once = SND_ALIAS | SND_ASYNC | SND_SYSTEM;
    let (alias, flags) = match cue {
        Cue::Alarm => (w!("Notification.Looping.Alarm"), once | SND_LOOP),
        Cue::Reminder => (w!("Notification.Reminder"), once),
    };
    // SAFETY: the alias is a static null-terminated string.
    if unsafe { PlaySoundW(alias, None, flags) }.as_bool() {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Stops the sound started by [`play_cue`].
pub fn stop_cue() {
    // Nothing to do when it fails: no sound was playing.
    // SAFETY: a null name stops the sound of this process.
    let _stopped = unsafe { PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
}
