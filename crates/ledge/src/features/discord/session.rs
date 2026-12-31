//! One connection to a running Discord, from the pipe to the controls.

use std::{path::Path, time::Duration};

use ledge_net::{
    Error, Secret, SecureUrl,
    discord::{ClientId, DISCORD_URL, Discord, Event, OAuth, VoiceChannel, VoiceSettings},
};
use ledge_win::pipe::{Interrupter, PipeStream};

use super::{Refusal, keys, worker::Request};

/// Discord opens the first free one.
const PIPES: std::ops::Range<u8> = 0..10;
/// Commands and clicks interrupt the wait, so it only bounds the answer to a command.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Session {
    discord: Discord<PipeStream>,
    client: ClientId,
    secret: Secret,
    pub interrupter: Interrupter,
    /// True once the commands of the voice are accepted.
    pub is_ready: bool,
    pub settings: VoiceSettings,
    pub channel: Option<VoiceChannel>,
}

/// Why there is no session, or no control.
pub enum Obstacle {
    NotRunning,
    NeedsPermission,
    Refused(Refusal),
}

impl From<Error> for Obstacle {
    fn from(error: Error) -> Self {
        match error {
            Error::LoginRefused(_) => Self::Refused(Refusal::Secret),
            Error::Refused(_) => Self::Refused(Refusal::Voice),
            _ => Self::NotRunning,
        }
    }
}

impl Session {
    pub fn open(client: &ClientId) -> Result<Self, Obstacle> {
        let secret = keys::secret(client).ok_or(Obstacle::Refused(Refusal::Secret))?;
        let pipe = find_pipe().ok_or(Obstacle::NotRunning)?;
        let interrupter = pipe.interrupter();
        let discord = Discord::connect(pipe, client).map_err(|error| match error {
            Error::Refused(_) => Obstacle::Refused(Refusal::Application),
            other => other.into(),
        })?;
        Ok(Self {
            discord,
            client: client.clone(),
            secret,
            interrupter,
            is_ready: false,
            settings: VoiceSettings::default(),
            channel: None,
        })
    }

    /// Uses the permission given earlier.
    pub fn resume(&mut self) -> Result<(), Obstacle> {
        let known = keys::tokens(&self.client).ok_or(Obstacle::NeedsPermission)?;
        let is_accepted = !known.is_expired && self.discord.authenticate(&known.access).is_ok();
        if !is_accepted {
            let tokens = match self.service()?.refresh(&known.refresh) {
                Err(Error::LoginRefused(_)) => return Err(Obstacle::NeedsPermission),
                other => other?,
            };
            keys::save_tokens(&self.client, &tokens);
            self.discord.authenticate(&tokens.access)?;
        }
        self.start()
    }

    /// Discord asks the user, who may take minutes to answer.
    pub fn authorize(&mut self) -> Result<(), Obstacle> {
        let code = self.discord.authorize(&self.client)?;
        let tokens = self.service()?.exchange(&code)?;
        keys::save_tokens(&self.client, &tokens);
        self.discord.authenticate(&tokens.access)?;
        self.start()
    }

    fn start(&mut self) -> Result<(), Obstacle> {
        self.discord.subscribe()?;
        self.settings = self.discord.voice_settings()?;
        self.channel = self.discord.voice_channel()?;
        self.is_ready = true;
        Ok(())
    }

    fn service(&self) -> ledge_net::Result<OAuth> {
        let service = SecureUrl::parse(DISCORD_URL)?;
        Ok(OAuth::new(
            service,
            self.client.clone(),
            self.secret.clone(),
        ))
    }

    /// Waits for Discord or for the interrupter. Returns true when something changed.
    pub fn listen(&mut self) -> ledge_net::Result<bool> {
        match self.discord.poll_event()? {
            None | Some(Event::SpeakingStarted(_) | Event::SpeakingStopped(_)) => {
                return Ok(false);
            }
            Some(Event::VoiceSettings(settings)) => self.settings = settings,
            Some(Event::ChannelSelected(None)) => self.channel = None,
            Some(Event::ChannelSelected(Some(_))) => {
                self.channel = self.discord.voice_channel()?;
            }
        }
        Ok(true)
    }

    pub fn control(&mut self, request: &Request) -> ledge_net::Result<()> {
        match request {
            Request::SetMicrophone(microphone) => {
                self.settings = self.discord.set_microphone(*microphone)?;
            }
            Request::SetSound(sound) => self.settings = self.discord.set_sound(*sound)?,
            Request::SelectInput(device) => self.settings = self.discord.select_input(device)?,
            Request::SelectOutput(device) => {
                self.settings = self.discord.select_output(device)?;
            }
            Request::HangUp => {
                self.discord.hang_up()?;
                self.channel = None;
            }
            Request::Configure(_) | Request::Authorize | Request::OpenDeveloperPage => {}
        }
        Ok(())
    }
}

fn find_pipe() -> Option<PipeStream> {
    PIPES
        .map(|number| format!(r"\\?\pipe\discord-ipc-{number}"))
        .find_map(|path| PipeStream::open(Path::new(&path), READ_TIMEOUT).ok()?)
}
