//! Reads what is around the PC, each part no more often than it needs.

use std::{
    mem,
    time::{Duration, Instant},
};

use ledge_core::text::sanitize;
use ledge_win::{
    Error, bluetooth,
    drives::{self, DriveLetter},
    power, wifi,
};

use super::{
    drives::{DriveRow, Leaving},
    nearby::{Listing, NAME_LIMIT, Nearby, shown_name},
    pages::Page,
};

const DEVICES: Duration = Duration::from_secs(3);
const DRIVES: Duration = Duration::from_secs(2);
/// A scan takes a few seconds, and slows the connection down.
const SCAN: Duration = Duration::from_secs(10);
/// Each answer costs a little of the battery that it tells.
const BATTERIES: Duration = Duration::from_secs(30);

/// When to do something again.
#[derive(Default)]
struct Due(Option<Instant>);

impl Due {
    /// Returns true when the time has come, and starts to wait again.
    fn take(&mut self, period: Duration, now: Instant) -> bool {
        let is_due = self.0.is_none_or(|next| now >= next);
        if is_due {
            self.0 = Some(now + period);
        }
        is_due
    }
}

#[derive(Default)]
pub struct Scout {
    pub nearby: Nearby,
    devices: Due,
    scan: Due,
    batteries: Due,
    drives: Due,
}

impl Scout {
    /// Reads the lists that `page` shows. Returns true when they changed.
    pub fn read_lists(&mut self, page: Page) -> bool {
        let before = self.nearby.clone();
        match page {
            Page::Home => {
                self.read_network();
                self.read_devices();
                if self.drives.take(DRIVES, Instant::now()) {
                    self.read_drives();
                }
            }
            Page::Wifi => {
                self.read_network();
                self.read_networks();
            }
            Page::Bluetooth => self.read_devices(),
            Page::Sound | Page::Power => {}
        }
        self.nearby != before
    }

    /// The devices answer slowly: call it once the lists are on the screen. Returns true when it read.
    pub fn read_batteries(&mut self, page: Page) -> bool {
        let is_due = page == Page::Bluetooth && self.batteries.take(BATTERIES, Instant::now());
        if is_due {
            // Without Bluetooth there is no battery, which is not a failure.
            self.nearby.batteries = power::device_batteries().unwrap_or_default();
        }
        is_due
    }

    /// The panel opens: what was said of a drive is old.
    pub fn forget_ejections(&mut self) {
        for row in &mut self.nearby.drives {
            row.leaving = Leaving::NotAsked;
        }
    }

    /// Changes what the row of a drive says. Returns false when the drive is not in the list.
    pub fn mark(&mut self, letter: DriveLetter, leaving: Leaving) -> bool {
        let mut rows = self.nearby.drives.iter_mut();
        let row = rows.find(|row| row.drive.letter == letter);
        row.map(|row| row.leaving = leaving).is_some()
    }

    pub fn read_drives(&mut self) {
        let former = mem::take(&mut self.nearby.drives);
        let clean = |mut drive: drives::Drive| {
            drive.label = sanitize(&drive.label, NAME_LIMIT);
            DriveRow::new(drive, &former)
        };
        self.nearby.drives = drives::plugged().into_iter().map(clean).collect();
    }

    fn read_network(&mut self) {
        let name = wifi::connected_name().ok().flatten();
        self.nearby.network = name.map(|name| shown_name(&name));
    }

    /// Only for the page of the networks: Windows may ask the user for the location permission.
    fn read_networks(&mut self) {
        if self.scan.take(SCAN, Instant::now()) {
            match wifi::scan() {
                // The list is refused too, and the page tells why.
                Ok(()) | Err(Error::WifiAccess) => {}
                Err(error) => eprintln!("ledge: cannot look for networks: {error}"),
            }
        }
        let networks = wifi::networks().map(|mut list| {
            for network in &mut list {
                network.name = shown_name(&network.name);
            }
            list
        });
        self.nearby.networks = Listing::from(networks);
    }

    fn read_devices(&mut self) {
        if self.devices.take(DEVICES, Instant::now()) {
            let devices = bluetooth::paired().map(|mut list| {
                for device in &mut list {
                    device.name = shown_name(&device.name);
                }
                list
            });
            self.nearby.devices = Listing::from(devices);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_opening_forgets_a_refusal() {
        let letter = DriveLetter('E');
        let drive = drives::Drive {
            letter,
            label: String::new(),
            kind: drives::DriveKind::Disk,
            free: 0,
            total: 1,
        };
        let mut scout = Scout::default();
        assert!(!scout.mark(letter, Leaving::Asked));
        scout.nearby.drives = vec![DriveRow::new(drive, &[])];
        assert!(scout.mark(letter, Leaving::InUse));
        assert_eq!(scout.nearby.drives[0].leaving, Leaving::InUse);
        scout.forget_ejections();
        assert_eq!(scout.nearby.drives[0].leaving, Leaving::NotAsked);
    }

    #[test]
    fn a_reading_waits_for_its_period() {
        let start = Instant::now();
        let mut due = Due::default();
        assert!(due.take(SCAN, start));
        assert!(!due.take(SCAN, start + SCAN / 2));
        assert!(due.take(SCAN, start + SCAN));
        assert!(!due.take(SCAN, start + SCAN));
    }
}
