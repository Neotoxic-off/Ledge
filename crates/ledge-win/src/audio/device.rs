//! The devices that play or record sound.

use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            DEVICE_STATE_ACTIVE, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            eCapture, eMultimedia, eRender,
        },
        System::Com::{CLSCTX_ALL, STGM_READ, StructuredStorage::PropVariantToStringAlloc},
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
    core::Interface,
};

use crate::{
    Result,
    interop::{create_object, take_string},
};

/// Identifies a device, also after a restart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AudioDeviceId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Speakers and headphones.
    Output,
    /// Microphones.
    Input,
}

impl Direction {
    const fn flow(self) -> EDataFlow {
        match self {
            Self::Output => eRender,
            Self::Input => eCapture,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRole {
    /// Windows plays or records sound with this device.
    Default,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: AudioDeviceId,
    pub name: String,
    pub role: DeviceRole,
}

/// Lists the connected devices that can play or record sound.
///
/// # Errors
/// Fails when the audio service does not run.
pub fn devices(direction: Direction) -> Result<Vec<AudioDevice>> {
    let enumerator: IMMDeviceEnumerator = create_object(&MMDeviceEnumerator)?;
    // A PC without any device has no default one, which is not an error here.
    let default = default_of(direction).and_then(|device| id_of(&device)).ok();
    // SAFETY: takes no pointer.
    let collection =
        unsafe { enumerator.EnumAudioEndpoints(direction.flow(), DEVICE_STATE_ACTIVE) }?;
    // SAFETY: only reads.
    let count = unsafe { collection.GetCount() }?;
    (0..count)
        .map(|index| {
            // SAFETY: takes no pointer; a wrong index makes the call fail.
            let device = unsafe { collection.Item(index) }?;
            describe(&device, default.as_ref())
        })
        .collect()
}

/// The device Windows plays sound on.
pub(super) fn default_device() -> Result<IMMDevice> {
    default_of(Direction::Output)
}

fn default_of(direction: Direction) -> Result<IMMDevice> {
    let enumerator: IMMDeviceEnumerator = create_object(&MMDeviceEnumerator)?;
    // SAFETY: takes no pointer.
    Ok(unsafe { enumerator.GetDefaultAudioEndpoint(direction.flow(), eMultimedia) }?)
}

/// Opens one of the services of a device.
pub(super) fn activate<T: Interface>(device: &IMMDevice) -> Result<T> {
    // SAFETY: no activation data is passed, and `T` checks the interface it receives.
    Ok(unsafe { device.Activate(CLSCTX_ALL, None) }?)
}

pub(super) fn id_of(device: &IMMDevice) -> Result<AudioDeviceId> {
    // SAFETY: the returned string is freed by `take_string`.
    let id = unsafe { device.GetId() }?;
    Ok(AudioDeviceId(take_string(id)))
}

fn describe(device: &IMMDevice, default: Option<&AudioDeviceId>) -> Result<AudioDevice> {
    let id = id_of(device)?;
    // SAFETY: takes no pointer.
    let properties: IPropertyStore = unsafe { device.OpenPropertyStore(STGM_READ) }?;
    // SAFETY: the key is a static value.
    let name = unsafe { properties.GetValue(&PKEY_Device_FriendlyName) }?;
    // SAFETY: `name` is a valid property that outlives the call.
    let name = take_string(unsafe { PropVariantToStringAlloc(&raw const name) }?);
    let role = if default == Some(&id) {
        DeviceRole::Default
    } else {
        DeviceRole::Other
    };
    Ok(AudioDevice { id, name, role })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_named_device_is_the_default_when_there_are_any() -> Result<()> {
        let devices = devices(Direction::Output)?;
        let defaults = devices
            .iter()
            .filter(|device| device.role == DeviceRole::Default);
        assert_eq!(defaults.count(), usize::from(!devices.is_empty()));
        assert!(devices.iter().all(|device| !device.name.is_empty()));
        Ok(())
    }
}
