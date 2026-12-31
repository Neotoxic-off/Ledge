//! The voice call of Discord, through an application that the user registers with Discord.
//! The token of the Discord program itself is never read.

mod keys;
mod session;
mod setup_page;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};

use ledge_core::switch::Switch;
use ledge_net::{
    Secret,
    discord::{ClientId, Microphone, VoiceChannel, VoiceSettings},
};
use ledge_win::shell::Waker;
use serde::{Deserialize, Serialize};

use crate::{
    bar::{LivePill, Picture},
    features::PanelKind,
    kept::Kept,
    worker::Worker,
};
pub use view::CallView;
use worker::{Doorbell, Request};

pub const CALL_ICON: char = '\u{E95B}';
const MICROPHONE_ICON: char = '\u{E720}';
const MUTED_ICON: char = '\u{EC54}';
const PILL_WIDTH: f32 = 160.0;

/// The application is public; its secret is in the Credential Manager.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordSettings {
    pub application: Option<String>,
}

/// What the worker last reported.
#[derive(Clone, Default)]
struct CallState {
    link: CallLink,
    settings: VoiceSettings,
    /// `None` outside a call.
    channel: Option<VoiceChannel>,
}

/// How far Ledge is from the controls of the call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CallLink {
    /// No application is set, or the feature is off.
    #[default]
    NotConfigured,
    /// Discord is closed. Ledge looks for it from time to time.
    NotRunning,
    /// The user has to allow the application in Discord.
    NeedsPermission,
    /// Discord shows its question to the user.
    Asking,
    Refused(Refusal),
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// Discord does not know the application.
    Application,
    /// Discord does not let the application control the voice.
    Voice,
    /// The secret is wrong.
    Secret,
}

pub struct Calls {
    worker: Worker<Request, CallState>,
    /// Wakes the worker while it listens to Discord.
    doorbell: Arc<Doorbell>,
    settings: Kept<DiscordSettings>,
    state: RefCell<CallState>,
    switch: Cell<Switch>,
    revision: Cell<u64>,
}

impl Calls {
    pub fn start(waker: Waker, settings: Kept<DiscordSettings>) -> Self {
        let doorbell = Arc::new(Doorbell::default());
        let bell = Arc::clone(&doorbell);
        let run = move |requests: &_, reporter: &_| worker::run(requests, reporter, &bell);
        Self {
            worker: Worker::start("discord", waker, run),
            doorbell,
            settings,
            state: RefCell::default(),
            switch: Cell::new(Switch::Off),
            revision: Cell::new(0),
        }
    }

    /// Applies the setting, when it changed.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch {
            self.configure();
        }
    }

    pub fn poll(&self) {
        if let Some(latest) = self.worker.updates().last() {
            self.state.replace(latest);
            self.revision.set(self.revision.get() + 1);
        }
    }

    /// Shown during a call only.
    pub fn pill(&self) -> Option<LivePill> {
        let state = self.state.borrow();
        let channel = state.channel.as_ref()?;
        let (subject, glyph) = match state.settings.microphone {
            Microphone::On => ("Call, microphone on", MICROPHONE_ICON),
            Microphone::Muted => ("Call, microphone muted", MUTED_ICON),
        };
        Some(LivePill {
            panel: PanelKind::Call,
            subject,
            picture: Picture::Glyph(glyph),
            title: channel.name.as_str().to_owned(),
            progress: None,
            width: PILL_WIDTH,
        })
    }

    fn state(&self) -> CallState {
        self.state.borrow().clone()
    }

    fn request(&self, request: Request) {
        self.worker.request(request);
        self.doorbell.ring();
    }

    /// Replaces the application of the user. The permission given to the old one is forgotten.
    fn set_application(&self, client: &ClientId, secret: &Secret) -> ledge_win::Result<()> {
        keys::save_secret(client, secret)?;
        keys::forget_tokens()?;
        self.settings
            .change(|settings| settings.application = Some(client.as_str().to_owned()));
        self.configure();
        Ok(())
    }

    fn configure(&self) {
        let settings = self.settings.get();
        let client = settings
            .application
            .as_deref()
            .filter(|_| self.switch.get().is_on())
            .and_then(|id| ClientId::parse(id).ok());
        self.request(Request::Configure(client));
    }
}

impl CallLink {
    /// One sentence that says what is missing.
    const fn explanation(self) -> &'static str {
        match self {
            Self::NotConfigured => "No Discord application is set.",
            Self::NotRunning => {
                "Discord is closed; Ledge connects within a minute after it starts."
            }
            Self::NeedsPermission => {
                "Discord must ask you once whether your application may control the call."
            }
            Self::Asking => "Answer the question in the Discord window.",
            Self::Refused(Refusal::Application) => {
                "Discord does not know this application id: check it in the Discord page."
            }
            Self::Refused(Refusal::Secret) => {
                "Discord refused the client secret: copy it again from the OAuth2 page."
            }
            Self::Refused(Refusal::Voice) => {
                "Discord refused the voice permission: it gives it only to accounts listed as testers of the application, so add yours in the App Testers page and allow it."
            }
            Self::Ready => "",
        }
    }
}
