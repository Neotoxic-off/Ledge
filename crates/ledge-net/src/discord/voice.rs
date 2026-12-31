//! Voice settings and channels.

use serde::Deserialize;

use super::id::{ChannelId, DeviceId};
use crate::PlainText;

const MAX_DEVICES: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Microphone {
    #[default]
    On,
    Muted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sound {
    #[default]
    On,
    Deafened,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoiceSettings {
    pub microphone: Microphone,
    pub sound: Sound,
    pub input: DeviceList,
    pub output: DeviceList,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceList {
    pub selected: DeviceId,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    #[serde(default)]
    pub name: PlainText,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VoiceChannel {
    pub id: ChannelId,
    #[serde(default)]
    pub name: PlainText,
}

/// Every field is optional: events and answers may hold only what changed.
#[derive(Deserialize)]
pub(super) struct SettingsUpdate {
    mute: Option<bool>,
    deaf: Option<bool>,
    input: Option<DeviceUpdate>,
    output: Option<DeviceUpdate>,
}

#[derive(Deserialize)]
struct DeviceUpdate {
    device_id: Option<DeviceId>,
    available_devices: Option<Vec<Device>>,
}

impl VoiceSettings {
    pub(super) fn apply(&mut self, update: SettingsUpdate) {
        if let Some(mute) = update.mute {
            self.microphone = if mute {
                Microphone::Muted
            } else {
                Microphone::On
            };
        }
        if let Some(deaf) = update.deaf {
            self.sound = if deaf { Sound::Deafened } else { Sound::On };
        }
        if let Some(input) = update.input {
            self.input.apply(input);
        }
        if let Some(output) = update.output {
            self.output.apply(output);
        }
    }
}

impl DeviceList {
    fn apply(&mut self, update: DeviceUpdate) {
        if let Some(selected) = update.device_id {
            self.selected = selected;
        }
        if let Some(mut devices) = update.available_devices {
            devices.truncate(MAX_DEVICES);
            self.devices = devices;
        }
    }
}
