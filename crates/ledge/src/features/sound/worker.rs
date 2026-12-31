//! Talks to the audio service, which may take a while to answer.

use std::{path::Path, sync::mpsc::Receiver, time::Duration};

use ledge_win::{
    Error, Result,
    apps::{LaunchTarget, launch},
    audio::{
        self, AudioDeviceId, AudioSession, AudioWatcher, Direction, Mute, SessionOwner, Volume,
    },
};

use super::{Channel, DeviceChoice, PlayingApp, SoundState, Update};
use crate::worker::{Reporter, Wake, wait};

/// How often the volumes are read again while the panel is open.
const PERIOD: Duration = Duration::from_millis(300);
const SETTINGS_PAGE: &str = "ms-settings:sound";

pub enum Request {
    /// The devices changed: follow the volume of the one now in use.
    Follow,
    Watch(bool),
    SetVolume(Channel, Volume),
    SetMute(Channel, Mute),
    UseDevice(AudioDeviceId),
    OpenWindowsSettings,
}

/// What the thread remembers between two requests.
struct Session {
    is_watched: bool,
    choice: DeviceChoice,
    watcher: Option<AudioWatcher>,
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    let mut session = Session {
        is_watched: false,
        choice: DeviceChoice::Possible,
        watcher: follow(reporter),
    };
    loop {
        let first = match wait(requests, session.is_watched.then_some(PERIOD)) {
            Wake::Request(request) => Some(request),
            Wake::Timeout => None,
            Wake::Closed => return,
        };
        // A drag sends many requests: all of them are applied before one reading.
        let mut must_follow = false;
        for request in first.into_iter().chain(requests.try_iter()) {
            must_follow |= matches!(request, Request::Follow);
            session.apply(&request);
        }
        if must_follow {
            session.watcher = follow(reporter);
        }
        if (session.is_watched || must_follow)
            && !reporter.report(Update::State(read(session.choice)))
        {
            return;
        }
    }
}

/// Without it the bar shows the volume only while the panel is open.
fn follow(reporter: &Reporter<Update>) -> Option<AudioWatcher> {
    let reporter = reporter.clone();
    let started = AudioWatcher::start(move |change| {
        // Nobody listens any more once Ledge is closing.
        let _is_heard = reporter.report(Update::Windows(change));
    });
    started
        .inspect_err(|error| eprintln!("ledge: cannot follow the volume: {error}"))
        .ok()
}

impl Session {
    fn apply(&mut self, request: &Request) {
        if let Request::Watch(is_watched) = request {
            self.is_watched = *is_watched;
        }
        match change(request) {
            Ok(()) => {}
            Err(Error::DeviceChoiceUnsupported(_)) => self.choice = DeviceChoice::Refused,
            Err(error) => eprintln!("ledge: cannot change the sound: {error}"),
        }
    }
}

fn change(request: &Request) -> Result<()> {
    match request {
        Request::Follow | Request::Watch(_) => Ok(()),
        Request::SetVolume(Channel::Master, volume) => audio::set_master_volume(*volume),
        Request::SetVolume(Channel::App(process), volume) => {
            audio::set_process_volume(*process, *volume)
        }
        Request::SetMute(Channel::Master, mute) => audio::set_master_mute(*mute),
        Request::SetMute(Channel::App(process), mute) => audio::set_process_mute(*process, *mute),
        Request::UseDevice(device) => audio::set_default_device(device),
        Request::OpenWindowsSettings => launch(LaunchTarget::Link(SETTINGS_PAGE)),
    }
}

/// A computer without a sound device has nothing to show, which is not an error.
fn read(choice: DeviceChoice) -> SoundState {
    SoundState {
        master: audio::master().ok(),
        apps: playing_apps(&audio::sessions().unwrap_or_default()),
        outputs: audio::devices(Direction::Output).unwrap_or_default(),
        inputs: audio::devices(Direction::Input).unwrap_or_default(),
        choice,
    }
}

/// One entry per process, in the order Windows gives them.
fn playing_apps(sessions: &[AudioSession]) -> Vec<PlayingApp> {
    let mut apps: Vec<PlayingApp> = Vec::new();
    for session in sessions {
        let SessionOwner::Process { id, program } = &session.owner else {
            continue;
        };
        if apps.iter().any(|app| app.process == *id) {
            continue;
        }
        apps.push(PlayingApp {
            process: *id,
            name: name_of(&session.name, program.as_deref()),
            level: session.level,
        });
    }
    apps
}

fn name_of(given: &str, program: Option<&Path>) -> String {
    let stem = program.and_then(Path::file_stem);
    match stem {
        Some(stem) => stem.to_string_lossy().into_owned(),
        None if given.is_empty() => "Unknown program".to_owned(),
        None => given.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ledge_win::{audio::Level, process::ProcessId};

    use super::*;

    fn session(id: u32, program: Option<&str>) -> AudioSession {
        AudioSession {
            owner: SessionOwner::Process {
                id: ProcessId(id),
                program: program.map(PathBuf::from),
            },
            name: String::new(),
            level: Level {
                volume: Volume::FULL,
                mute: Mute::Audible,
            },
        }
    }

    #[test]
    fn a_process_with_several_sessions_appears_once() {
        let sessions = [
            session(1, Some(r"C:\Apps\player.exe")),
            session(1, Some(r"C:\Apps\player.exe")),
            session(2, None),
        ];
        let names: Vec<String> = playing_apps(&sessions)
            .into_iter()
            .map(|app| app.name)
            .collect();
        assert_eq!(names, ["player", "Unknown program"]);
    }
}
