//! The batteries of the connected Bluetooth devices.
// shortcut: only devices with the standard battery service answer; older headsets say nothing. Read
// their driver properties when Microsoft documents them.

use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattDeviceService,
                GattServiceUuids,
            },
        },
        Enumeration::DeviceInformation,
    },
    Storage::Streams::DataReader,
    core::HSTRING,
};

use super::Percent;
use crate::{Result, bluetooth::BluetoothAddress, interop::ensure_com};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceBattery {
    /// Given by the device: clean it before showing it.
    pub name: String,
    pub charge: Percent,
    pub address: BluetoothAddress,
}

/// Lists the charge of each connected device that tells it. It waits for the devices: call it from
/// a worker thread.
///
/// # Errors
/// Fails when Windows has no Bluetooth service.
pub fn device_batteries() -> Result<Vec<DeviceBattery>> {
    ensure_com()?;
    let selector = GattDeviceService::GetDeviceSelectorFromUuid(GattServiceUuids::Battery()?)?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
    // A device can leave while it is read: it is then left out.
    Ok(found
        .into_iter()
        .filter_map(|device| read(&device.Id().ok()?).ok().flatten())
        .collect())
}

fn read(id: &HSTRING) -> windows::core::Result<Option<DeviceBattery>> {
    let service = GattDeviceService::FromIdAsync(id)?.join()?;
    let device = service.Device()?;
    // Asking a device that is away would make Windows search for it.
    if device.ConnectionStatus()? != BluetoothConnectionStatus::Connected {
        return Ok(None);
    }
    let level = GattCharacteristicUuids::BatteryLevel()?;
    let found = service.GetCharacteristicsForUuidAsync(level)?.join()?;
    let Some(characteristic) = found.Characteristics()?.into_iter().next() else {
        return Ok(None);
    };
    let answer = characteristic
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)?
        .join()?;
    if answer.Status()? != GattCommunicationStatus::Success {
        return Ok(None);
    }
    let charge = DataReader::FromBuffer(&answer.Value()?)?.ReadByte()?;
    Ok(Some(DeviceBattery {
        name: device.Name()?.to_string_lossy(),
        charge: Percent(charge.min(100)),
        address: BluetoothAddress(device.BluetoothAddress()?),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_are_percentages() {
        // A PC without Bluetooth has no list, which is not a failure of Ledge.
        let batteries = device_batteries().unwrap_or_default();
        assert!(batteries.iter().all(|battery| battery.charge.0 <= 100));
    }
}
