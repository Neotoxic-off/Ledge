//! What Discord announces without being asked.

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use super::{
    id::{ChannelId, UserId},
    voice::{SettingsUpdate, VoiceSettings},
};

pub(super) const VOICE_SETTINGS: &str = "VOICE_SETTINGS_UPDATE";
pub(super) const CHANNEL_SELECT: &str = "VOICE_CHANNEL_SELECT";
pub(super) const SPEAKING_START: &str = "SPEAKING_START";
pub(super) const SPEAKING_STOP: &str = "SPEAKING_STOP";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    VoiceSettings(VoiceSettings),
    /// The channel the user joined, `None` after leaving.
    ChannelSelected(Option<ChannelId>),
    SpeakingStarted(UserId),
    SpeakingStopped(UserId),
}

/// An event as it comes, before a settings change is merged into the known settings.
pub(super) enum RawEvent {
    VoiceSettings(SettingsUpdate),
    ChannelSelected(Option<ChannelId>),
    SpeakingStarted(UserId),
    SpeakingStopped(UserId),
}

#[derive(Deserialize)]
struct ChannelSelection {
    channel_id: Option<ChannelId>,
}

#[derive(Deserialize)]
struct Speaker {
    user_id: UserId,
}

impl RawEvent {
    /// `None` for an event that Ledge does not use or cannot read.
    pub(super) fn parse(name: &str, content: Value) -> Option<Self> {
        match name {
            VOICE_SETTINGS => read(content).map(Self::VoiceSettings),
            CHANNEL_SELECT => read(content)
                .map(|selection: ChannelSelection| Self::ChannelSelected(selection.channel_id)),
            SPEAKING_START => {
                read(content).map(|speaker: Speaker| Self::SpeakingStarted(speaker.user_id))
            }
            SPEAKING_STOP => {
                read(content).map(|speaker: Speaker| Self::SpeakingStopped(speaker.user_id))
            }
            _ => None,
        }
    }
}

fn read<T: DeserializeOwned>(content: Value) -> Option<T> {
    serde_json::from_value(content).ok()
}
