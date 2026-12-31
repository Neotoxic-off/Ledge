#![windows_subsystem = "windows"]

mod app;
mod bar;
mod guardian;
mod ui;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};
use app::App;
use ledge_win::{instance::InstanceLock, shell, taskbar};

const JOURNAL_FILE: &str = "restore.json";

fn main() -> anyhow::Result<()> {
    let journal = journal_path()?;
    match env::args().nth(1).as_deref() {
        None => run(&journal),
        Some(guardian::ARGUMENT) => guardian::watch(&journal),
        Some("restore") => {
            shell::request_close()?;
            Ok(taskbar::restore(&journal)?)
        }
        Some(other) => bail!("unknown argument `{other}`; expected nothing or `restore`"),
    }
}

fn run(journal: &Path) -> anyhow::Result<()> {
    let Some(_lock) = InstanceLock::acquire()? else {
        return Ok(());
    };
    let state = journal.to_owned();
    let outcome: anyhow::Result<()> =
        shell::run(journal, guardian::HEARTBEAT, |_waker| App::start(state));
    taskbar::restore(journal)?;
    outcome
}

fn journal_path() -> anyhow::Result<PathBuf> {
    let local = env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    let folder = Path::new(&local).join("Ledge");
    fs::create_dir_all(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    Ok(folder.join(JOURNAL_FILE))
}
