//! Volume of the computer and of each application, and the devices in use.

mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    io,
    time::{Duration, Instant},
};

use ledge_win::{
    audio::{AudioChange, AudioDevice, AudioDeviceId, DeviceRole, Direction, Level, Mute, Volume},
    process::ProcessId,
    shell::Waker,
};

use super::PanelKind;
use crate::{
    bar::{LivePill, Percent, Picture},
    worker::Worker,
};
pub use view::SoundView;
use worker::Request;

/// One notch of the wheel, as a part of the full volume.
const STEP: f32 = 0.02;
/// How long the bar shows a new volume.
const SHOWN_AFTER_CHANGE: Duration = Duration::from_millis(1500);
const MUTED_ICON: char = '\u{E74F}';
/// From silent to loud.
const VOLUME_ICONS: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];

/// A program that plays, or recently played, a sound.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayingApp {
    pub process: ProcessId,
    pub name: String,
    pub level: Level,
}

/// What Windows last reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundState {
    /// `None` when no device can play sound.
    pub master: Option<Level>,
    pub apps: Vec<PlayingApp>,
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    pub choice: DeviceChoice,
}

/// Whether Windows lets Ledge change the device in use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeviceChoice {
    #[default]
    Possible,
    Refused,
}

pub enum Update {
    State(SoundState),
    Windows(AudioChange),
}

/// What a volume belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Master,
    App(ProcessId),
}

pub struct Sound {
    state: RefCell<SoundState>,
    /// When the volume of the PC changed last.
    changed: Cell<Option<Instant>>,
    worker: Worker<Request, Update>,
}

impl Sound {
    pub fn start(waker: Waker) -> io::Result<Self> {
        let worker = Worker::start("sound", waker, worker::run);
        // The bar shows the volume before any request.
        worker.begin()?;
        Ok(Self {
            state: RefCell::default(),
            changed: Cell::default(),
            worker,
        })
    }

    pub fn state(&self) -> SoundState {
        self.state.borrow().clone()
    }

    /// Takes the reports of the worker.
    pub fn poll(&self) {
        let earlier = self.state.borrow().master;
        for update in self.worker.updates() {
            match update {
                Update::State(latest) => {
                    self.state.replace(latest);
                }
                Update::Windows(AudioChange::Master(level)) => {
                    self.state.borrow_mut().master = Some(level);
                }
                // Another device may have another volume.
                Update::Windows(AudioChange::Devices) => self.request(Request::Follow),
            }
        }
        let latest = self.state.borrow().master;
        if earlier.is_some() && latest.is_some() && earlier != latest {
            self.changed.set(Some(Instant::now()));
        }
    }

    /// The volume with the moment it leaves the bar, just after it changed.
    pub fn news_pill(&self, width: f32) -> Option<(LivePill, Instant)> {
        let until = self.changed.get()? + SHOWN_AFTER_CHANGE;
        let volume = self.state.borrow().master?.volume;
        let percent = Percent::of(f64::from(volume.value()));
        let pill = LivePill {
            panel: PanelKind::Sound,
            subject: "Volume",
            picture: Picture::Glyph(self.icon()),
            title: format!("{}%", percent.get()),
            progress: Some(percent),
            width,
        };
        (Instant::now() < until).then_some((pill, until))
    }

    /// The sign of the bar, which follows the volume.
    pub fn icon(&self) -> char {
        match self.state.borrow().master {
            Some(level) if level.mute == Mute::Audible => volume_icon(level.volume),
            _ => MUTED_ICON,
        }
    }

    pub fn use_device(&self, device: &AudioDeviceId) {
        self.request(Request::UseDevice(device.clone()));
    }

    pub fn open_windows_settings(&self) {
        self.request(Request::OpenWindowsSettings);
    }

    /// Follows the changes made by other programs, or stops.
    pub fn set_watched(&self, is_watched: bool) {
        self.request(Request::Watch(is_watched));
    }

    pub fn set_volume(&self, channel: Channel, value: f32) {
        let volume = Volume::new(value);
        // Shown at once, so that the slider stays under the pointer.
        self.update(channel, |level| level.volume = volume);
        self.request(Request::SetVolume(channel, volume));
    }

    /// Turns the volume by notches of the wheel; positive is louder.
    pub fn turn(&self, channel: Channel, steps: f32) {
        if let Some(level) = self.state.borrow().level(channel) {
            let volume = level.volume.changed_by(steps * STEP);
            self.request(Request::SetVolume(channel, volume));
        }
        self.update(channel, |level| {
            level.volume = level.volume.changed_by(steps * STEP);
        });
    }

    pub fn toggle_mute(&self, channel: Channel) {
        let Some(level) = self.state.borrow().level(channel) else {
            return;
        };
        let mute = match level.mute {
            Mute::Muted => Mute::Audible,
            Mute::Audible => Mute::Muted,
        };
        self.update(channel, |shown| shown.mute = mute);
        self.request(Request::SetMute(channel, mute));
    }

    fn update(&self, channel: Channel, change: impl FnOnce(&mut Level)) {
        if let Some(level) = self.state.borrow_mut().level_mut(channel) {
            change(level);
        }
    }

    fn request(&self, request: Request) {
        if !self.worker.send(request) {
            eprintln!("ledge: the sound thread has stopped");
        }
    }
}

fn volume_icon(volume: Volume) -> char {
    let [silent, low, medium, loud] = VOLUME_ICONS;
    match volume.value() {
        ..0.005 => silent,
        ..0.34 => low,
        ..0.67 => medium,
        _ => loud,
    }
}

impl SoundState {
    /// Where the sound goes now.
    pub fn output(&self) -> Option<&AudioDevice> {
        self.outputs
            .iter()
            .find(|device| device.role == DeviceRole::Default)
    }

    pub fn devices(&self, direction: Direction) -> &[AudioDevice] {
        match direction {
            Direction::Output => &self.outputs,
            Direction::Input => &self.inputs,
        }
    }

    pub fn level(&self, channel: Channel) -> Option<Level> {
        match channel {
            Channel::Master => self.master,
            Channel::App(process) => self
                .apps
                .iter()
                .find(|app| app.process == process)
                .map(|app| app.level),
        }
    }

    fn level_mut(&mut self, channel: Channel) -> Option<&mut Level> {
        match channel {
            Channel::Master => self.master.as_mut(),
            Channel::App(process) => self
                .apps
                .iter_mut()
                .find(|app| app.process == process)
                .map(|app| &mut app.level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_has_its_own_level() {
        let level = |volume| Level {
            volume: Volume::new(volume),
            mute: Mute::Audible,
        };
        let mut state = SoundState {
            master: Some(level(0.5)),
            apps: vec![PlayingApp {
                process: ProcessId(7),
                name: "player".to_owned(),
                level: level(0.2),
            }],
            ..SoundState::default()
        };
        if let Some(app) = state.level_mut(Channel::App(ProcessId(7))) {
            *app = level(0.9);
        }
        assert_eq!(state.level(Channel::Master), Some(level(0.5)));
        assert_eq!(state.level(Channel::App(ProcessId(7))), Some(level(0.9)));
        assert_eq!(state.level(Channel::App(ProcessId(8))), None);
    }

    #[test]
    fn icon_follows_the_volume() {
        let icons = [0.0, 0.2, 0.5, 1.0].map(|value| volume_icon(Volume::new(value)));
        assert_eq!(icons, VOLUME_ICONS);
    }
}
