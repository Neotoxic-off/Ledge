//! The phones of the user, over the local network.

mod device;
mod messages;
mod news;
mod notifications;
mod requests;
mod sharing;
mod state_block;
mod store;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

use ledge_core::{settings::ClipboardSync, switch::Switch};
use ledge_phone::{Command, DeviceId, Event, EventKind, PairedDevice, PhoneRequest, Trust};
use ledge_win::{clipboard::Version, shell::Waker};

use crate::{
    bar::{LivePill, Picture},
    features::PanelKind,
    worker::Worker,
};
use device::{Device, Link, caller};
use news::News;
use store::PhoneStore;
pub use view::PhoneView;
use worker::{Request, Update};

pub const PHONE_ICON: char = '\u{E8EA}';
const CALL_ICON: char = '\u{E717}';
const PILL_WIDTH: f32 = 220.0;

pub struct Phone {
    worker: Worker<Request, Update>,
    state: RefCell<PhoneState>,
    switch: Cell<Switch>,
    clipboard_sync: Cell<ClipboardSync>,
    /// The last content of the clipboard that needs no sending.
    shared_clipboard: Cell<Option<Version>>,
    revision: Cell<u64>,
}

#[derive(Default)]
struct PhoneState {
    devices: Vec<Device>,
    /// The notification received last, for a short while.
    news: Option<News>,
    /// Why the phones cannot be reached.
    problem: Option<String>,
}

impl Phone {
    /// `paired` is the file that lists the phones the user accepted.
    pub fn start(waker: Waker, paired: PathBuf) -> Self {
        let store = Arc::new(PhoneStore { paired });
        let run = move |requests: &_, reporter: &_, own| {
            worker::run(requests, reporter, &own, &store);
        };
        Self {
            worker: Worker::start_linked("phone", waker, run),
            state: RefCell::default(),
            switch: Cell::new(Switch::Off),
            clipboard_sync: Cell::new(ClipboardSync::OnClick),
            shared_clipboard: Cell::default(),
            revision: Cell::new(0),
        }
    }

    /// Applies the settings, when they changed.
    pub fn follow(&self, switch: Switch, clipboard_sync: ClipboardSync) {
        self.follow_sharing(clipboard_sync);
        if self.switch.replace(switch) != switch {
            self.worker.request(Request::Follow(switch));
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            self.revision.set(self.revision.get() + 1);
            let mut state = self.state.borrow_mut();
            match update {
                Update::Started(paired) => state.restart(paired),
                Update::Stopped => *state = PhoneState::default(),
                Update::Failed(problem) => {
                    *state = PhoneState {
                        problem: Some(problem),
                        ..PhoneState::default()
                    };
                }
                Update::Event(event) => {
                    let device = event.device.clone();
                    News::follow(&mut state.news, &event, Instant::now());
                    state.take(*event);
                    drop(state);
                    self.sync_clipboard(&device);
                }
            }
        }
    }

    pub fn unseen(&self) -> usize {
        let state = self.state.borrow();
        state.devices.iter().map(|device| device.unseen).sum()
    }

    /// A call that rings on a phone.
    pub fn pill(&self) -> Option<LivePill> {
        let state = self.state.borrow();
        let call = state
            .devices
            .iter()
            .find_map(|device| device.call.as_ref())?;
        Some(LivePill {
            panel: PanelKind::Phone,
            subject: "Incoming call",
            picture: Picture::Glyph(CALL_ICON),
            title: caller(call).to_owned(),
            progress: None,
            width: PILL_WIDTH,
        })
    }

    /// The notification that just came, and when its pill leaves the bar.
    pub fn news_pill(&self) -> Option<(LivePill, Instant)> {
        let state = self.state.borrow();
        state.news.as_ref()?.pill(Instant::now())
    }

    /// The ringer stops, so the call leaves the bar.
    fn silence(&self, device: &DeviceId) {
        self.change(device, |known| known.call = None);
        self.ask(device, PhoneRequest::MuteRinger);
    }

    fn mark_seen(&self) {
        let mut state = self.state.borrow_mut();
        state.news = None;
        for device in &mut state.devices {
            device.unseen = 0;
        }
    }

    fn tell(&self, device: &DeviceId, notice: &str) {
        self.change(device, |known| known.notice = Some(notice.to_owned()));
    }

    fn ask(&self, device: &DeviceId, request: PhoneRequest) {
        self.send(device, Command::Request(request));
    }

    fn send(&self, device: &DeviceId, command: Command) {
        self.worker.request(Request::Send(device.clone(), command));
    }

    fn change<T>(&self, device: &DeviceId, change: impl FnOnce(&mut Device) -> T) -> Option<T> {
        let mut state = self.state.borrow_mut();
        let known = state.devices.iter_mut().find(|known| known.id == *device);
        known.map(change)
    }
}

impl PhoneState {
    fn restart(&mut self, paired: Vec<PairedDevice>) {
        let devices = paired
            .into_iter()
            .map(|phone| Device::away(phone.id, phone.name));
        *self = Self {
            devices: devices.collect(),
            ..Self::default()
        };
    }

    fn take(&mut self, event: Event) {
        let known = self
            .devices
            .iter_mut()
            .find(|device| device.id == event.device);
        match (known, event.kind) {
            (Some(device), kind) => device.take(kind),
            (None, kind @ EventKind::Connected { .. }) => {
                let mut device = Device::away(event.device, String::new());
                device.take(kind);
                self.devices.push(device);
            }
            (None, _) => {}
        }
        // A phone that was never accepted is forgotten as soon as it leaves.
        self.devices
            .retain(|device| device.link == Link::Connected || device.trust == Trust::Paired);
    }
}
