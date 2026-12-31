//! The thread that reads the devices.

use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use ledge_win::{
    Result,
    drives::{self, DriveLetter, FixedDrive},
    graphics::GraphicsCard,
    traffic::{Carried, Link, carried},
};

use super::{Device, Speeds};
use crate::{
    bar::Percent,
    worker::{Reporter, Wake, wait},
};

/// That of the other meters.
const PERIOD: Duration = Duration::from_secs(2);

pub enum Request {
    /// What the bar shows from now on.
    Watch(Vec<Device>),
    OpenDrive(DriveLetter),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    Graphics { name: String, load: Percent },
    Drives(Vec<FixedDrive>),
    Network { link: Option<Link>, speeds: Speeds },
}

pub fn work(requests: &Receiver<Request>, reporter: &Reporter<Finding>) {
    let mut reader = Reader::default();
    let mut watched: Vec<Device> = Vec::new();
    loop {
        match wait(requests, (!watched.is_empty()).then_some(PERIOD)) {
            Wake::Request(Request::Watch(devices)) => {
                reader.keep(&devices);
                watched = devices;
            }
            Wake::Request(Request::OpenDrive(letter)) => {
                if let Err(error) = drives::open(letter) {
                    eprintln!("ledge: cannot open a drive: {error}");
                }
                continue;
            }
            Wake::Timeout => {}
            Wake::Closed => return,
        }
        for &device in &watched {
            match reader.read(device) {
                Ok(Some(finding)) => {
                    if !reporter.report(finding) {
                        return;
                    }
                }
                Ok(None) => {}
                Err(error) => eprintln!("ledge: cannot read {device:?}: {error}"),
            }
        }
    }
}

/// What must be known from one reading to the next.
#[derive(Default)]
struct Reader {
    card: Option<GraphicsCard>,
    carried: Option<(Carried, Instant)>,
}

impl Reader {
    /// Lets go of what is not watched any more.
    fn keep(&mut self, devices: &[Device]) {
        if !devices.contains(&Device::Graphics) {
            self.card = None;
        }
        if !devices.contains(&Device::Network) {
            self.carried = None;
        }
    }

    /// `None` for the first reading of what needs two of them.
    fn read(&mut self, device: Device) -> Result<Option<Finding>> {
        match device {
            Device::Graphics => self.read_graphics(),
            Device::Disks => drives::fixed().map(|drives| Some(Finding::Drives(drives))),
            Device::Network => self.read_network(Instant::now()),
        }
    }

    fn read_graphics(&mut self) -> Result<Option<Finding>> {
        let Some(card) = &self.card else {
            self.card = Some(GraphicsCard::open()?);
            return Ok(None);
        };
        Ok(Some(Finding::Graphics {
            name: card.name.clone(),
            load: Percent::of(card.load()?),
        }))
    }

    fn read_network(&mut self, now: Instant) -> Result<Option<Finding>> {
        let latest = carried()?.map(|carried| (carried, now));
        let earlier = std::mem::replace(&mut self.carried, latest);
        let speeds = earlier
            .zip(latest)
            .map(|((before, then), (after, _))| speeds(before, after, now - then));
        Ok(Some(Finding::Network {
            link: latest.map(|(carried, _)| carried.link),
            speeds: speeds.unwrap_or_default(),
        }))
    }
}

/// Another connection counts from its own start: nothing can be compared.
fn speeds(before: Carried, after: Carried, elapsed: Duration) -> Speeds {
    if before.interface != after.interface {
        return Speeds::default();
    }
    let milliseconds = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let per_second = |from: u64, to: u64| {
        let bytes = to.saturating_sub(from).saturating_mul(1000);
        bytes.checked_div(milliseconds).unwrap_or(0)
    };
    Speeds {
        download: per_second(before.received, after.received),
        upload: per_second(before.sent, after.sent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(interface: u32, received: u64, sent: u64) -> Carried {
        Carried {
            interface,
            link: Link::Ethernet,
            received,
            sent,
        }
    }

    #[test]
    fn speeds_are_told_for_one_second() {
        let two_seconds = Duration::from_secs(2);
        let found = speeds(at(1, 1000, 50), at(1, 5000, 250), two_seconds);
        let expected = Speeds {
            download: 2000,
            upload: 100,
        };
        assert_eq!(found, expected);
    }

    #[test]
    fn what_cannot_be_compared_has_no_speed() {
        let second = Duration::from_secs(1);
        let none = Speeds::default();
        assert_eq!(speeds(at(1, 0, 0), at(2, 900, 900), second), none);
        assert_eq!(speeds(at(1, 900, 900), at(1, 0, 0), second), none);
        assert_eq!(speeds(at(1, 0, 0), at(1, 900, 900), Duration::ZERO), none);
    }

    #[test]
    fn the_drives_are_known_at_once() -> Result<()> {
        let found = Reader::default().read(Device::Disks)?;
        assert!(matches!(found, Some(Finding::Drives(ref drives)) if !drives.is_empty()));
        Ok(())
    }
}
