//! Everything Start asks Windows, away from the interface.

use std::{path::PathBuf, sync::mpsc::Receiver};

use ledge_win::{
    apps::{self, App, Icon, IconSize, LaunchTarget},
    files::{self, FoundFile},
};

use super::target::Target;
use crate::worker::{Reporter, Wake, wait};

/// Large enough for the 40 dip icon of a pinned app on a screen at 200%.
const ICON_SIZE: IconSize = IconSize(80);
const MAX_FILES: usize = 6;

pub enum ShellRequest {
    Apps,
    Icon(Target),
    Launch(Target),
    OpenFolder(PathBuf),
}

pub enum ShellUpdate {
    Apps(Vec<App>),
    /// `None` when Windows has no icon for this key.
    Icon(String, Option<Icon>),
}

pub fn serve_shell(requests: &Receiver<ShellRequest>, reporter: &Reporter<ShellUpdate>) {
    while let Wake::Request(request) = wait(requests, None) {
        if let Some(update) = answer(request)
            && !reporter.report(update)
        {
            return;
        }
    }
}

fn answer(request: ShellRequest) -> Option<ShellUpdate> {
    let outcome = match request {
        ShellRequest::Apps => apps::list().map(|found| Some(ShellUpdate::Apps(found))),
        ShellRequest::Icon(target) => {
            return Some(ShellUpdate::Icon(target.key(), icon_of(&target)));
        }
        ShellRequest::Launch(target) => launch(&target).map(|()| None),
        ShellRequest::OpenFolder(path) => apps::launch(LaunchTarget::File {
            path: &path,
            arguments: &[],
        })
        .map(|()| None),
    };
    outcome.unwrap_or_else(|error| {
        eprintln!("ledge: {error}");
        None
    })
}

fn icon_of(target: &Target) -> Option<Icon> {
    match target {
        Target::App(app) => apps::app_icon(&app.id, ICON_SIZE).ok(),
        Target::File(file) => apps::file_icon(&file.path, ICON_SIZE).ok(),
        Target::Page(_) | Target::Tool(_) | Target::Sum(_) => None,
    }
}

fn launch(target: &Target) -> ledge_win::Result<()> {
    match target {
        Target::App(app) => apps::launch(LaunchTarget::App {
            id: &app.id,
            arguments: &[],
        }),
        Target::File(file) => apps::launch(LaunchTarget::File {
            path: &file.path,
            arguments: &[],
        }),
        Target::Page(page) => apps::launch(LaunchTarget::Link(page.address)),
        // The interface opens a panel and copies a result by itself.
        Target::Tool(_) | Target::Sum(_) => Ok(()),
    }
}

/// The files found for a query.
pub struct FoundFiles {
    pub query: String,
    pub files: Vec<FoundFile>,
}

/// Searches the last query typed; those typed during a search are skipped.
pub fn serve_files(queries: &Receiver<String>, reporter: &Reporter<FoundFiles>) {
    while let Wake::Request(first) = wait(queries, None) {
        let query = queries.try_iter().last().unwrap_or(first);
        let files = files::search(&query, MAX_FILES);
        if !reporter.report(FoundFiles { query, files }) {
            return;
        }
    }
}
