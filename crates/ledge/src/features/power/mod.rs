//! Leaving the PC: lock, sleep, sign out, restart, shut down.

mod confirmation;
mod view;

use std::{cell::RefCell, sync::mpsc::Receiver};

use ledge_core::text::{CharLimit, sanitize};
use ledge_win::{
    Result,
    power::{self, DeviceBattery},
    shell::Waker,
};

use crate::worker::{Reporter, Wake, Worker, wait};
pub use view::PowerView;

const NAME_LIMIT: CharLimit = CharLimit(40);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

impl Exit {
    pub const ALL: [Self; 5] = [
        Self::Lock,
        Self::Sleep,
        Self::SignOut,
        Self::Restart,
        Self::ShutDown,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Lock => "Lock",
            Self::Sleep => "Sleep",
            Self::SignOut => "Sign out",
            Self::Restart => "Restart",
            Self::ShutDown => "Shut down",
        }
    }

    pub const fn sign(self) -> char {
        match self {
            Self::Lock => '\u{E72E}',
            Self::Sleep => '\u{E708}',
            Self::SignOut => '\u{F3B1}',
            Self::Restart => '\u{E72C}',
            Self::ShutDown => '\u{E7E8}',
        }
    }

    /// A question comes first when open programs would close.
    pub const fn must_confirm(self) -> bool {
        matches!(self, Self::Restart | Self::ShutDown)
    }

    fn perform(self) -> Result<()> {
        match self {
            Self::Lock => power::lock(),
            Self::Sleep => power::sleep(),
            Self::SignOut => power::sign_out(),
            Self::Restart => power::restart(),
            Self::ShutDown => power::shut_down(),
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct PowerState {
    pub devices: Vec<DeviceBattery>,
    /// What Windows refused last.
    pub refused: Option<Exit>,
}

struct ReadDevices;
struct Refused(Exit);

pub struct Power {
    state: RefCell<PowerState>,
    exits: Worker<Exit, Refused>,
    /// Apart from the exits: a device can take long to answer.
    devices: Worker<ReadDevices, Vec<DeviceBattery>>,
}

impl Power {
    pub fn start(waker: Waker) -> Self {
        Self {
            state: RefCell::default(),
            exits: Worker::start("power", waker, leave_on_request),
            devices: Worker::start("batteries", waker, read_on_request),
        }
    }

    pub fn poll(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(Refused(exit)) = self.exits.updates().last() {
            state.refused = Some(exit);
        }
        if let Some(devices) = self.devices.updates().last() {
            state.devices = devices;
        }
    }

    pub fn state(&self) -> PowerState {
        self.state.borrow().clone()
    }

    pub fn read_devices(&self) {
        if !self.devices.send(ReadDevices) {
            eprintln!("ledge: the batteries of the devices are no longer read");
        }
    }

    pub fn leave(&self, exit: Exit) {
        self.state.borrow_mut().refused = None;
        if !self.exits.send(exit) {
            self.state.borrow_mut().refused = Some(exit);
        }
    }
}

fn leave_on_request(requests: &Receiver<Exit>, reporter: &Reporter<Refused>) {
    while let Wake::Request(exit) = wait(requests, None) {
        if let Err(error) = exit.perform() {
            eprintln!("ledge: cannot leave the PC: {error}");
            if !reporter.report(Refused(exit)) {
                return;
            }
        }
    }
}

fn read_on_request(requests: &Receiver<ReadDevices>, reporter: &Reporter<Vec<DeviceBattery>>) {
    while let Wake::Request(ReadDevices) = wait(requests, None) {
        // Without Bluetooth there is no device, which is not a failure.
        let devices = power::device_batteries().unwrap_or_default();
        let cleaned = devices.into_iter().map(|device| DeviceBattery {
            name: sanitize(&device.name, NAME_LIMIT),
            ..device
        });
        if !reporter.report(cleaned.collect()) {
            return;
        }
    }
}
