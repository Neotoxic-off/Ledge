//! A second Ledge process that gives the taskbar back when the first one dies or hangs.
//!
//! The guardian reads a pipe held by Ledge. A closed pipe means Ledge is gone, a silent one
//! means it hangs.

use std::{
    env,
    io::{self, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use anyhow::Context;
use ledge_win::{
    banners,
    instance::InstanceLock,
    pointer_focus, pointers,
    process::{self, ProcessId},
    taskbar, window_border, windows_list,
};

pub const ARGUMENT: &str = "--guardian";
pub const HEARTBEAT: Duration = Duration::from_secs(2);
const SILENCE_LIMIT: Duration = Duration::from_secs(6);
// Waking from sleep can look like one silence, so a hang needs two in a row.
const SILENCES_BEFORE_HANG: u32 = 2;
/// Two seconds in all.
const LOCK_ATTEMPTS: u32 = 20;
const LOCK_PAUSE: Duration = Duration::from_millis(100);

pub struct Guardian {
    process: Child,
    pipe: ChildStdin,
}

impl Guardian {
    pub fn start() -> anyhow::Result<Self> {
        let program = env::current_exe().context("cannot locate ledge.exe")?;
        let mut process = Command::new(program)
            .arg(ARGUMENT)
            .arg(std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot start the guardian")?;
        let pipe = process.stdin.take().context("the guardian has no pipe")?;
        Ok(Self { process, pipe })
    }

    /// Tells the guardian that Ledge is alive. Replaces a guardian that stopped, which may
    /// have shown the taskbar again.
    pub fn beat(&mut self, journal: &Path) -> anyhow::Result<()> {
        if self.process.try_wait()?.is_none() && self.pipe.write_all(&[1]).is_ok() {
            return Ok(());
        }
        *self = Self::start()?;
        Ok(taskbar::hide(journal)?)
    }
}

/// Undoes every change made to Windows. Does no harm when there is none.
pub fn give_back(journal: &Path) -> anyhow::Result<()> {
    let taskbar = taskbar::restore(journal);
    let banners = banners::give_back(&journal.with_file_name(banners::JOURNAL_FILE));
    let borders = window_border::reset_all();
    let windows = journal.parent().map_or(Ok(()), give_windows_back);
    // One failure must not prevent the other repairs.
    pointers::restore().context("cannot give the pointers back")?;
    taskbar.context("cannot give the taskbar back")?;
    windows?;
    banners.context("cannot give the banners of Windows back")?;
    borders.context("cannot give the windows their borders back")
}

/// Gives back the windows that Ledge hid, pinned or made see-through, and the focus that followed the mouse.
pub fn give_windows_back(folder: &Path) -> anyhow::Result<()> {
    let focus = pointer_focus::give_back(&folder.join(pointer_focus::JOURNAL_FILE));
    windows_list::give_all_back(folder).context("cannot give every window back")?;
    focus.context("cannot give the focus back to the clicks")
}

/// Runs in the guardian process until Ledge is gone, then restores the taskbar.
pub fn watch(journal: &Path, ledge: Option<ProcessId>) -> anyhow::Result<()> {
    let (sender, beats) = mpsc::channel();
    thread::spawn(move || {
        let mut byte = [0_u8; 1];
        // An error or an empty read both mean that Ledge is gone; dropping `sender` says so.
        while matches!(io::stdin().read(&mut byte), Ok(1)) && sender.send(()).is_ok() {}
    });
    if wait_until_gone(&beats, SILENCE_LIMIT) == Ending::Hung {
        // Its frozen windows would stay over the taskbar, and keep a new Ledge from starting.
        // The pipe is still open, so this process is the one that started the guardian.
        if let Some(Err(error)) = ledge.map(process::end) {
            eprintln!("ledge: cannot end the frozen Ledge: {error}");
        }
        return give_back(journal);
    }
    // The lock is kept while restoring, so that a Ledge that starts now hides the taskbar after.
    match lock_of_the_dead()? {
        Some(_lock) => give_back(journal),
        None => Ok(()),
    }
}

/// `None` when another Ledge has already taken over: the taskbar is its business.
fn lock_of_the_dead() -> anyhow::Result<Option<InstanceLock>> {
    for _ in 0..LOCK_ATTEMPTS {
        // Windows may close the pipe of a process a little before its lock.
        if let Some(lock) = InstanceLock::acquire()? {
            return Ok(Some(lock));
        }
        thread::sleep(LOCK_PAUSE);
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Closed,
    Hung,
}

fn wait_until_gone(beats: &Receiver<()>, silence_limit: Duration) -> Ending {
    let mut silences = 0;
    while silences < SILENCES_BEFORE_HANG {
        match beats.recv_timeout(silence_limit) {
            Ok(()) => silences = 0,
            Err(RecvTimeoutError::Timeout) => silences += 1,
            Err(RecvTimeoutError::Disconnected) => return Ending::Closed,
        }
    }
    Ending::Hung
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(60);
    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn wait_returns_at_once_when_the_pipe_closes() {
        let (sender, beats) = mpsc::channel();
        drop(sender);
        let start = Instant::now();
        assert_eq!(wait_until_gone(&beats, LONG), Ending::Closed);
        assert!(start.elapsed() < LONG);
    }

    #[test]
    fn wait_returns_after_two_silences() {
        let (_sender, beats) = mpsc::channel();
        let start = Instant::now();
        assert_eq!(wait_until_gone(&beats, SHORT), Ending::Hung);
        assert!(start.elapsed() >= SHORT * SILENCES_BEFORE_HANG);
    }
}
