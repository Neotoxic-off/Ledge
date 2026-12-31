//! The graphics card, the drives and the network, read only while the bar shows them.

#[cfg(test)]
mod pictures;
mod reader;
mod view;
mod words;

use std::cell::{Cell, Ref, RefCell};

use ledge_core::{
    downloads::ByteCount,
    settings::{BarModules, Module},
};
use ledge_win::{
    drives::{DriveLetter, FixedDrive},
    shell::Waker,
    traffic::Link,
};

use super::{
    PanelKind,
    meters::{latest, pushed},
};
use crate::{
    bar::{Form, Meter, Percent, TrafficPill},
    ui::sign_of,
    worker::Worker,
};
use reader::{Finding, Request, work};
pub use view::DevicesView;
use words::speed_in_words;

/// A part of the PC that a pill shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Graphics,
    Disks,
    Network,
}

impl Device {
    const ALL: [Self; 3] = [Self::Graphics, Self::Disks, Self::Network];

    const fn module(self) -> Module {
        match self {
            Self::Graphics => Module::Graphics,
            Self::Disks => Module::Disk,
            Self::Network => Module::Network,
        }
    }
}

/// In bytes per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Speeds {
    download: u64,
    upload: u64,
}

/// What was read. The latest value of a history is the last one.
#[derive(Default)]
struct Known {
    /// The name of the graphics card.
    card: String,
    graphics: Vec<Percent>,
    /// Empty before the first reading.
    drives: Vec<FixedDrive>,
    /// `None` when the PC is offline.
    link: Option<Link>,
    speeds: Vec<Speeds>,
}

impl Known {
    fn learn(&mut self, finding: Finding) {
        match finding {
            Finding::Graphics { name, load } => {
                self.card = name;
                self.graphics = pushed(std::mem::take(&mut self.graphics), Some(load));
            }
            Finding::Drives(drives) => self.drives = drives,
            Finding::Network { link, speeds } => {
                self.link = link;
                self.speeds = pushed(std::mem::take(&mut self.speeds), Some(speeds));
            }
        }
    }

    /// Old readings say nothing once the pill comes back.
    fn forget(&mut self, device: Device) {
        match device {
            Device::Graphics => self.graphics.clear(),
            Device::Disks => self.drives.clear(),
            Device::Network => self.speeds.clear(),
        }
    }

    /// The speeds now.
    fn speeds(&self) -> Speeds {
        self.speeds.last().copied().unwrap_or_default()
    }

    /// The room on the drive of Windows.
    fn free(&self) -> String {
        let system = self.drives.iter().find(|drive| drive.is_system);
        system.map_or_else(
            || "Reading".to_owned(),
            |drive| format!("{} free", ByteCount(drive.free)),
        )
    }
}

pub struct Devices {
    worker: Worker<Request, Finding>,
    watched: RefCell<Vec<Device>>,
    known: RefCell<Known>,
    /// Counts what the thread reported, so that the panel knows when to draw again.
    revision: Cell<u64>,
}

impl Devices {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("devices", waker, work),
            watched: RefCell::default(),
            known: RefCell::default(),
            revision: Cell::default(),
        }
    }

    pub fn poll(&self) {
        for finding in self.worker.updates() {
            self.known.borrow_mut().learn(finding);
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    /// Reads what the bar shows, and nothing else.
    pub fn follow(&self, modules: &BarModules) {
        let (wanted, others): (Vec<Device>, Vec<Device>) = Device::ALL
            .into_iter()
            .partition(|device| modules.switch(device.module()).is_on());
        if *self.watched.borrow() == wanted {
            return;
        }
        for device in others {
            self.known.borrow_mut().forget(device);
        }
        self.watched.replace(wanted.clone());
        self.worker.request(Request::Watch(wanted));
    }

    pub fn graphics(&self) -> Meter {
        let history = self.known().graphics.clone();
        Meter {
            panel: PanelKind::Graphics,
            name: "Graphics card",
            sign: sign_of(PanelKind::Graphics),
            load: latest(&history),
            form: Form::Trace(history),
        }
    }

    pub fn disk(&self) -> Meter {
        let known = self.known();
        let system = known.drives.iter().find(|drive| drive.is_system);
        Meter {
            panel: PanelKind::Disks,
            name: "Disk",
            sign: sign_of(PanelKind::Disks),
            load: system.map_or(Percent::of(0.0), fullness),
            form: Form::Room(known.free()),
        }
    }

    pub fn traffic(&self) -> TrafficPill {
        let speeds = self.known().speeds();
        TrafficPill {
            download: speed_in_words(speeds.download),
            upload: speed_in_words(speeds.upload),
        }
    }

    fn known(&self) -> Ref<'_, Known> {
        self.known.borrow()
    }

    fn open_drive(&self, letter: DriveLetter) {
        self.worker.request(Request::OpenDrive(letter));
    }
}

fn fullness(drive: &FixedDrive) -> Percent {
    Percent::of_total(used(drive), drive.total)
}

const fn used(drive: &FixedDrive) -> u64 {
    drive.total.saturating_sub(drive.free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_leaves_the_bar_is_forgotten() {
        let mut known = Known::default();
        assert_eq!(
            (known.free().as_str(), known.speeds().upload),
            ("Reading", 0)
        );
        known.learn(Finding::Drives(vec![FixedDrive {
            letter: DriveLetter('C'),
            free: 212 << 30,
            total: 848 << 30,
            is_system: true,
        }]));
        assert_eq!(known.free(), "212 GB free");
        assert_eq!(
            known
                .drives
                .iter()
                .map(fullness)
                .max_by_key(|one| one.get()),
            Some(Percent::of(0.75))
        );
        let speeds = Speeds {
            download: 9,
            upload: 4,
        };
        known.learn(Finding::Network {
            link: Some(Link::WiFi),
            speeds,
        });
        assert_eq!(known.speeds(), speeds);
        for device in Device::ALL {
            known.forget(device);
        }
        assert_eq!((known.drives.len(), known.speeds.len()), (0, 0));
    }
}
