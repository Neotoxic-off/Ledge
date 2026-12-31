//! The voice commands.

use std::{
    io::{Read, Write},
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    connection::{Connection, Request},
    event::{self, Event, RawEvent},
    id::{ChannelId, ClientId, DeviceId},
    oauth::AuthorizationCode,
    voice::{Microphone, SettingsUpdate, Sound, VoiceChannel, VoiceSettings},
};
use crate::{Error, Result, Secret};

/// `rpc` allows hanging up, the two others reading and changing the voice settings.
const SCOPES: [&str; 3] = ["rpc", "rpc.voice.read", "rpc.voice.write"];
const RPC_VERSION: u32 = 1;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
/// The user has to click in a Discord dialog.
const AUTHORIZE_TIMEOUT: Duration = Duration::from_mins(3);
const SUBSCRIBE: &str = "SUBSCRIBE";
const UNSUBSCRIBE: &str = "UNSUBSCRIBE";

/// One connection to a running Discord.
///
/// The pipe is a stream to `\\?\pipe\discord-ipc-0` (then 1 to 9). Its reads must give up with `TimedOut` or
/// `WouldBlock` after a short time, otherwise [`Discord::poll_event`] blocks until the next event.
pub struct Discord<P> {
    connection: Connection<P>,
    settings: VoiceSettings,
    speaking_channel: Option<ChannelId>,
}

impl<P: Read + Write> Discord<P> {
    /// Greets Discord and waits until it is ready.
    ///
    /// # Errors
    /// When the pipe fails or Discord refuses `client_id`.
    pub fn connect(pipe: P, client_id: &ClientId) -> Result<Self> {
        let mut connection = Connection::new(pipe);
        let greeting = json!({ "v": RPC_VERSION, "client_id": client_id });
        connection.greet(&greeting, "READY", COMMAND_TIMEOUT)?;
        Ok(Self {
            connection,
            settings: VoiceSettings::default(),
            speaking_channel: None,
        })
    }

    /// Asks the user, in Discord, to allow the application.
    ///
    /// # Errors
    /// When the user refuses or does not answer within three minutes.
    pub fn authorize(&mut self, client_id: &ClientId) -> Result<AuthorizationCode> {
        let request = Request {
            command: "AUTHORIZE",
            event: None,
            arguments: json!({ "client_id": client_id, "scopes": SCOPES }),
        };
        let answer = self.connection.call(&request, AUTHORIZE_TIMEOUT)?;
        answer
            .get("code")
            .and_then(Value::as_str)
            .map(AuthorizationCode::new)
            .ok_or(Error::Protocol("Discord sent no authorization code"))
    }

    /// Needed before every command below.
    ///
    /// # Errors
    /// When the token is expired or refused.
    pub fn authenticate(&mut self, access_token: &Secret) -> Result<()> {
        let arguments = json!({ "access_token": access_token.expose() });
        self.command("AUTHENTICATE", arguments).map(drop)
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn voice_settings(&mut self) -> Result<VoiceSettings> {
        let answer = self.command("GET_VOICE_SETTINGS", json!({}))?;
        self.merge_settings(answer)
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn set_microphone(&mut self, microphone: Microphone) -> Result<VoiceSettings> {
        self.change_settings(json!({ "mute": microphone == Microphone::Muted }))
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn set_sound(&mut self, sound: Sound) -> Result<VoiceSettings> {
        self.change_settings(json!({ "deaf": sound == Sound::Deafened }))
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn select_input(&mut self, device: &DeviceId) -> Result<VoiceSettings> {
        self.change_settings(json!({ "input": { "device_id": device } }))
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn select_output(&mut self, device: &DeviceId) -> Result<VoiceSettings> {
        self.change_settings(json!({ "output": { "device_id": device } }))
    }

    /// The channel the user is in, if any.
    ///
    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn voice_channel(&mut self) -> Result<Option<VoiceChannel>> {
        let answer = self.command("GET_SELECTED_VOICE_CHANNEL", json!({}))?;
        serde_json::from_value(answer)
            .map_err(|_| Error::Protocol("the Discord channel is not valid"))
    }

    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn hang_up(&mut self) -> Result<()> {
        self.command("SELECT_VOICE_CHANNEL", json!({ "channel_id": null }))
            .map(drop)
    }

    /// Asks for the voice settings and channel events.
    ///
    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn subscribe(&mut self) -> Result<()> {
        self.subscription(SUBSCRIBE, event::VOICE_SETTINGS, json!({}))?;
        self.subscription(SUBSCRIBE, event::CHANNEL_SELECT, json!({}))
    }

    /// Moves the speaking events to `channel`, or stops them with `None`.
    ///
    /// # Errors
    /// When Discord refuses or the pipe fails.
    pub fn watch_speaking(&mut self, channel: Option<&ChannelId>) -> Result<()> {
        if self.speaking_channel.as_ref() == channel {
            return Ok(());
        }
        if let Some(previous) = self.speaking_channel.take() {
            self.speaking_subscription(UNSUBSCRIBE, &previous)?;
        }
        if let Some(channel) = channel {
            self.speaking_subscription(SUBSCRIBE, channel)?;
            self.speaking_channel = Some(channel.clone());
        }
        Ok(())
    }

    /// The next event, or `None` when a read of the pipe timed out.
    ///
    /// # Errors
    /// When the pipe fails or Discord closes it.
    pub fn poll_event(&mut self) -> Result<Option<Event>> {
        let event = self.connection.next_event()?;
        Ok(event.map(|event| match event {
            RawEvent::VoiceSettings(update) => {
                self.settings.apply(update);
                Event::VoiceSettings(self.settings.clone())
            }
            RawEvent::ChannelSelected(channel) => Event::ChannelSelected(channel),
            RawEvent::SpeakingStarted(user) => Event::SpeakingStarted(user),
            RawEvent::SpeakingStopped(user) => Event::SpeakingStopped(user),
        }))
    }

    fn speaking_subscription(&mut self, command: &str, channel: &ChannelId) -> Result<()> {
        for name in [event::SPEAKING_START, event::SPEAKING_STOP] {
            self.subscription(command, name, json!({ "channel_id": channel }))?;
        }
        Ok(())
    }

    fn subscription(&mut self, command: &str, event: &str, arguments: Value) -> Result<()> {
        let request = Request {
            command,
            event: Some(event),
            arguments,
        };
        self.connection.call(&request, COMMAND_TIMEOUT).map(drop)
    }

    fn command(&mut self, command: &str, arguments: Value) -> Result<Value> {
        let request = Request {
            command,
            event: None,
            arguments,
        };
        self.connection.call(&request, COMMAND_TIMEOUT)
    }

    fn change_settings(&mut self, change: Value) -> Result<VoiceSettings> {
        let answer = self.command("SET_VOICE_SETTINGS", change)?;
        self.merge_settings(answer)
    }

    fn merge_settings(&mut self, answer: Value) -> Result<VoiceSettings> {
        let update: SettingsUpdate = serde_json::from_value(answer)
            .map_err(|_| Error::Protocol("the Discord voice settings are not valid"))?;
        self.settings.apply(update);
        Ok(self.settings.clone())
    }
}
