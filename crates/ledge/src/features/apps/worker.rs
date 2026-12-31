//! Starts apps and changes their volume, away from the interface.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

use ledge_core::identity::AppId;
use ledge_win::{
    Result,
    apps::{self, LaunchTarget, launch, open_with},
    audio::{SessionOwner, Volume, change_process_volume, sessions},
    jump_list::recent_files,
    process::ProcessId,
};

use crate::{
    desktop::AppKey,
    features::placement::program_of,
    worker::{Reporter, Wake, wait},
};

const MOST_RECENT: u32 = 8;
/// What one notch of the wheel changes.
const VOLUME_STEP: f32 = 0.02;

pub enum Request {
    Launch(AppId),
    Open(AppId, Vec<PathBuf>),
    /// The app, and the name under which Windows keeps its recent files.
    ReadRecent(AppId, apps::AppId),
    ChangeVolume {
        app: AppKey,
        owner: SoundOwner,
        steps: f32,
    },
}

pub enum Update {
    Recent(AppId, Vec<PathBuf>),
    /// `None` when the app plays nothing.
    Volume(AppKey, Option<Volume>),
}

/// The processes of an app. Some play their sound in another process of the same program.
pub struct SoundOwner {
    pub processes: Vec<ProcessId>,
    pub programs: Vec<PathBuf>,
}

impl SoundOwner {
    /// The process of a session of this app.
    fn process_of(&self, session: &SessionOwner) -> Option<ProcessId> {
        let SessionOwner::Process { id, program } = session else {
            return None;
        };
        let is_same_program = program
            .as_ref()
            .is_some_and(|program| self.programs.contains(program));
        (is_same_program || self.processes.contains(id)).then_some(*id)
    }
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    while let Wake::Request(request) = wait(requests, None) {
        match answer(request) {
            Ok(Some(update)) => {
                if !reporter.report(update) {
                    return;
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("ledge: an app refused a request: {error}"),
        }
    }
}

fn answer(request: Request) -> Result<Option<Update>> {
    match request {
        Request::Launch(app) => start(&app).map(|()| None),
        Request::Open(app, files) => {
            let app = apps::AppId(app.0);
            files.iter().try_for_each(|file| open_with(&app, file))?;
            Ok(None)
        }
        // An app that Windows does not know has no recent files.
        Request::ReadRecent(app, shell_id) => {
            let files = recent_files(&shell_id, MOST_RECENT).unwrap_or_default();
            Ok(Some(Update::Recent(app, files)))
        }
        Request::ChangeVolume { app, owner, steps } => {
            let volume = change_volume(&owner, steps * VOLUME_STEP)?;
            Ok(Some(Update::Volume(app, volume)))
        }
    }
}

fn start(app: &AppId) -> Result<()> {
    match program_of(app) {
        Some(path) => launch(LaunchTarget::File {
            path,
            arguments: &[],
        }),
        None => launch(LaunchTarget::App {
            id: &apps::AppId(app.0.clone()),
            arguments: &[],
        }),
    }
}

/// Returns the new volume of the first session.
fn change_volume(owner: &SoundOwner, change: f32) -> Result<Option<Volume>> {
    let mut processes: Vec<ProcessId> = sessions()?
        .iter()
        .filter_map(|session| owner.process_of(&session.owner))
        .collect();
    processes.sort_by_key(|process| process.0);
    processes.dedup();
    let volumes = processes
        .into_iter()
        .map(|process| change_process_volume(process, change))
        .collect::<Result<Vec<_>>>()?;
    Ok(volumes.first().copied())
}

/// The name of a file, for the menu.
pub fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_of_an_app_can_come_from_another_process() {
        let owner = SoundOwner {
            processes: vec![ProcessId(1)],
            programs: vec![PathBuf::from(r"C:\browser.exe")],
        };
        let session = |id, program: Option<&str>| SessionOwner::Process {
            id: ProcessId(id),
            program: program.map(PathBuf::from),
        };
        let process = |owned| owner.process_of(&owned);
        assert_eq!(process(session(1, None)), Some(ProcessId(1)));
        assert_eq!(
            process(session(2, Some(r"C:\browser.exe"))),
            Some(ProcessId(2))
        );
        assert_eq!(process(session(2, Some(r"C:\music.exe"))), None);
        assert_eq!(process(SessionOwner::System), None);
    }
}
