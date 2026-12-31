//! The paired Bluetooth devices. These calls wait: use them from a worker thread.

use windows::{
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
    },
    core::HSTRING,
};

use crate::{Result, interop::ensure_com};

/// Tells two devices with the same name apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BluetoothAddress(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeviceKind {
    Headphones,
    Mouse,
    Keyboard,
    Phone,
    Controller,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Link {
    Connected,
    /// Known, but away or off.
    Paired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    /// Given by the device: clean it before showing it.
    pub name: String,
    pub kind: DeviceKind,
    pub link: Link,
    pub address: BluetoothAddress,
}

impl DeviceKind {
    /// The "class of device" of the Bluetooth standard.
    const fn from_class(class: u32) -> Self {
        let minor = (class >> 2) & 0x3F;
        match (class >> 8) & 0x1F {
            2 => Self::Phone,
            4 if matches!(minor, 1 | 2 | 6) => Self::Headphones,
            5 if matches!(minor & 0xF, 1 | 2) => Self::Controller,
            5 if minor & 0x10 != 0 => Self::Keyboard,
            5 if minor & 0x20 != 0 => Self::Mouse,
            _ => Self::Other,
        }
    }

    /// The "appearance" of a Bluetooth Low Energy device.
    const fn from_appearance(appearance: u16) -> Self {
        match (appearance >> 6, appearance & 0x3F) {
            (1, _) => Self::Phone,
            (15, 1) => Self::Keyboard,
            (15, 2) => Self::Mouse,
            (15, 3 | 4) => Self::Controller,
            (37, _) => Self::Headphones,
            _ => Self::Other,
        }
    }
}

/// The devices paired with this PC, connected first.
///
/// # Errors
/// Fails when Windows does not list them.
pub fn paired() -> Result<Vec<PairedDevice>> {
    ensure_com()?;
    let classic = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let low_energy = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?;
    let mut found = read_all(&classic, read_classic)?;
    found.append(&mut read_all(&low_energy, read_low_energy)?);
    Ok(merged(found))
}

/// A device that leaves while it is read is left out.
fn read_all(
    selector: &HSTRING,
    read: impl Fn(&HSTRING) -> windows::core::Result<PairedDevice>,
) -> Result<Vec<PairedDevice>> {
    let found = DeviceInformation::FindAllAsyncAqsFilter(selector)?.join()?;
    Ok(found
        .into_iter()
        .filter_map(|device| read(&device.Id().ok()?).ok())
        .collect())
}

fn read_classic(id: &HSTRING) -> windows::core::Result<PairedDevice> {
    let device = BluetoothDevice::FromIdAsync(id)?.join()?;
    Ok(PairedDevice {
        name: device.Name()?.to_string_lossy(),
        kind: DeviceKind::from_class(device.ClassOfDevice()?.RawValue()?),
        link: link(device.ConnectionStatus()?),
        address: BluetoothAddress(device.BluetoothAddress()?),
    })
}

fn read_low_energy(id: &HSTRING) -> windows::core::Result<PairedDevice> {
    let device = BluetoothLEDevice::FromIdAsync(id)?.join()?;
    Ok(PairedDevice {
        name: device.Name()?.to_string_lossy(),
        kind: DeviceKind::from_appearance(device.Appearance()?.RawValue()?),
        link: link(device.ConnectionStatus()?),
        address: BluetoothAddress(device.BluetoothAddress()?),
    })
}

fn link(status: BluetoothConnectionStatus) -> Link {
    if status == BluetoothConnectionStatus::Connected {
        Link::Connected
    } else {
        Link::Paired
    }
}

/// A device that speaks both kinds of Bluetooth is listed twice by Windows.
fn merged(found: Vec<PairedDevice>) -> Vec<PairedDevice> {
    let mut unique: Vec<PairedDevice> = Vec::new();
    for device in found {
        match unique
            .iter_mut()
            .find(|known| known.address == device.address)
        {
            Some(known) => {
                known.link = known.link.min(device.link);
                known.kind = known.kind.min(device.kind);
            }
            None => unique.push(device),
        }
    }
    unique.sort_by(|one, other| (one.link, &one.name).cmp(&(other.link, &other.name)));
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_listed_twice_is_shown_once_and_connected_ones_come_first() {
        let device = |name: &str, kind, link, address| PairedDevice {
            name: name.to_owned(),
            kind,
            link,
            address: BluetoothAddress(address),
        };
        let list = merged(vec![
            device("Desk mouse", DeviceKind::Mouse, Link::Paired, 1),
            device("Travel buds", DeviceKind::Headphones, Link::Paired, 2),
            device("Travel buds", DeviceKind::Other, Link::Connected, 2),
        ]);
        let expected = [
            device("Travel buds", DeviceKind::Headphones, Link::Connected, 2),
            device("Desk mouse", DeviceKind::Mouse, Link::Paired, 1),
        ];
        assert_eq!(list, expected);
    }

    #[test]
    fn the_class_tells_the_kind() {
        let cases = [
            (0x24_0404, DeviceKind::Headphones),
            (0x24_0418, DeviceKind::Headphones),
            (0x24_0414, DeviceKind::Other),
            (0x5A_020C, DeviceKind::Phone),
            (0x00_2508, DeviceKind::Controller),
            (0x00_2540, DeviceKind::Keyboard),
            (0x00_2580, DeviceKind::Mouse),
            (0x00_010C, DeviceKind::Other),
        ];
        for (class, expected) in cases {
            assert_eq!(DeviceKind::from_class(class), expected, "{class:#X}");
        }
    }

    #[test]
    fn the_appearance_tells_the_kind() {
        let cases = [
            (0x0040, DeviceKind::Phone),
            (0x03C1, DeviceKind::Keyboard),
            (0x03C2, DeviceKind::Mouse),
            (0x03C4, DeviceKind::Controller),
            (0x0941, DeviceKind::Headphones),
            (0x0000, DeviceKind::Other),
        ];
        for (appearance, expected) in cases {
            assert_eq!(DeviceKind::from_appearance(appearance), expected);
        }
    }

    /// Prints no name: they are private.
    #[test]
    #[ignore = "reads the devices of this PC"]
    fn the_devices_of_this_pc_are_readable() -> Result<()> {
        println!("paired devices: {}", paired()?.len());
        Ok(())
    }
}
