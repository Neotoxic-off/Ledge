//! Gives Windows back as it was, then forgets the user's data if they want it.

use std::{
    env, fs, io,
    path::Path,
    process::{Command, Stdio},
};

use anyhow::Context;
use ledge_net::browser::HOST_NAME;
use ledge_win::{
    credentials,
    native_host::{self, Browser},
    question::{self, Answer},
    startup,
};

use crate::guardian;

pub const ARGUMENT: &str = "uninstall";
const TITLE: &str = "Uninstall Ledge";
const QUESTION: &str = "Windows will get its taskbar back.\n\n\
    Keep your notes, calendar, settings and accounts for another time?\n\n\
    Yes: keep them.\n\
    No: delete them for good. This cannot be undone.";

/// What stays on the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Data,
    Nothing,
}

/// Starts the program that asks and uninstalls. It closes this Ledge once the user has agreed.
pub fn start() -> io::Result<()> {
    Command::new(env::current_exe()?)
        .arg(ARGUMENT)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// `None` when the user gives up.
pub fn ask() -> Option<Kept> {
    match question::ask(TITLE, QUESTION) {
        Answer::Yes => Some(Kept::Data),
        Answer::No => Some(Kept::Nothing),
        Answer::Neither => None,
    }
}

/// Must run while no other Ledge does.
pub fn run(folder: &Path, journal: &Path, kept: Kept) -> anyhow::Result<()> {
    guardian::give_back(journal)?;
    startup::disable().context("cannot remove Ledge from the programs that start with Windows")?;
    for browser in Browser::ALL {
        native_host::unregister(browser, HOST_NAME)
            .with_context(|| format!("cannot disconnect {browser:?}"))?;
    }
    if kept == Kept::Nothing {
        credentials::delete_all().context("cannot delete the saved accounts")?;
        fs::remove_dir_all(folder)
            .with_context(|| format!("cannot delete {}", folder.display()))?;
    }
    question::tell(
        TITLE,
        "Ledge has left Windows as it was. You can now delete its program.",
    );
    Ok(())
}
