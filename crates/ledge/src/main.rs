#![windows_subsystem = "windows"]

mod alarm;
mod app;
mod bar;
mod browser_host;
mod commands;
mod desktop;
mod features;
mod guardian;
mod hour;
mod kept;
mod panel;
#[cfg(test)]
mod pictures;
mod preferences;
mod shortcuts;
mod ui;
mod uninstall;
mod worker;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
    time::Duration,
};

use anyhow::{Context, bail};
use app::App;
use ledge_win::{console, instance::InstanceLock, process::ProcessId, question, shell};

const JOURNAL_FILE: &str = "restore.json";
/// Ten seconds in all.
const CLOSE_ATTEMPTS: u32 = 20;
const CLOSE_PAUSE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let is_for_browser = browser_host::is_asked_by(&arguments);
    let is_from_script = arguments
        .first()
        .is_some_and(|one| one == commands::ARGUMENT);
    let outcome = if is_for_browser {
        browser_host::forward()
    } else if is_from_script {
        // A script without a console still gets the exit code.
        let _has_console = console::attach_to_parent();
        commands::send(&arguments[1..])
    } else {
        start(&arguments)
    };
    let Err(error) = outcome else {
        return ExitCode::SUCCESS;
    };
    eprintln!("ledge: {error:#}");
    let is_hidden =
        is_for_browser || is_from_script || arguments.iter().any(|one| one == guardian::ARGUMENT);
    if !is_hidden {
        // Without a console, this is the only way to know why Ledge did not start.
        question::tell("Ledge", &format!("{error:#}"));
    }
    ExitCode::FAILURE
}

fn start(arguments: &[String]) -> anyhow::Result<()> {
    let folder = data_folder()?;
    let journal = folder.join(JOURNAL_FILE);
    match arguments.first().map(String::as_str) {
        None => run(&folder, &journal, InstanceLock::acquire()?),
        Some(features::RESTARTED) => run(&folder, &journal, wait_for_lock()?),
        Some(guardian::ARGUMENT) => {
            let ledge = arguments.get(1).and_then(|id| id.parse().ok());
            guardian::watch(&journal, ledge.map(ProcessId))
        }
        Some("restore") => {
            shell::request_close()?;
            // A Ledge that does not answer keeps the lock; the taskbar comes back all the same.
            let _lock = wait_for_lock()?;
            guardian::give_back(&journal)
        }
        Some(uninstall::ARGUMENT) => {
            let Some(kept) = uninstall::ask() else {
                return Ok(());
            };
            shell::request_close()?;
            let _lock = wait_for_lock()?.context("the running Ledge does not close")?;
            uninstall::run(&folder, &journal, kept)
        }
        Some(other) => {
            bail!("unknown argument `{other}`; expected nothing, `do`, `restore` or `uninstall`")
        }
    }
}

/// Does nothing without the lock: another Ledge runs.
fn run(folder: &Path, journal: &Path, lock: Option<InstanceLock>) -> anyhow::Result<()> {
    let Some(_lock) = lock else {
        return Ok(());
    };
    // Those that a Ledge which could not finish left behind.
    if let Err(error) = guardian::give_windows_back(folder) {
        eprintln!("ledge: {error:#}");
    }
    let outcome: anyhow::Result<()> = shell::run(journal, guardian::HEARTBEAT, |waker| {
        App::start(folder, waker)
    });
    guardian::give_back(journal)?;
    outcome
}

/// Waits for the Ledge that runs to close.
fn wait_for_lock() -> anyhow::Result<Option<InstanceLock>> {
    for _ in 0..CLOSE_ATTEMPTS {
        if let Some(lock) = InstanceLock::acquire()? {
            return Ok(Some(lock));
        }
        thread::sleep(CLOSE_PAUSE);
    }
    Ok(None)
}

/// Where Ledge keeps the settings and the restore journal.
fn data_folder() -> anyhow::Result<PathBuf> {
    let local = env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    let folder = Path::new(&local).join("Ledge");
    fs::create_dir_all(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    Ok(folder)
}
