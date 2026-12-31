//! Tells when the volume, or the devices, change.

use std::sync::Arc;

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
            Endpoints::{
                IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                IAudioEndpointVolumeCallback_Impl,
            },
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
            MMDeviceEnumerator, eMultimedia,
        },
    },
    core::{PCWSTR, implement_decl},
};

use super::{
    Level, Volume,
    volume::{master, master_endpoint},
};
use crate::{Result, interop::create_object};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioChange {
    /// The volume of the default device.
    Master(Level),
    /// A device came, left or became the default one. The watcher still follows the previous
    /// default device: start another one.
    Devices,
}

type Callback = Arc<dyn Fn(AudioChange) + Send + Sync>;

/// Reports changes until it is dropped.
#[must_use = "changes are no longer reported once this is dropped"]
pub struct AudioWatcher {
    enumerator: IMMDeviceEnumerator,
    devices: IMMNotificationClient,
    /// Absent on a PC that has no device to play sound.
    volume: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
}

impl AudioWatcher {
    /// Calls `callback` from a thread of Windows, which it must not block. The watcher must not be
    /// dropped from the callback. The current volume is reported at once.
    ///
    /// # Errors
    /// Fails when the audio service does not run.
    pub fn start(callback: impl Fn(AudioChange) + Send + Sync + 'static) -> Result<Self> {
        let callback: Callback = Arc::new(callback);
        let enumerator: IMMDeviceEnumerator = create_object(&MMDeviceEnumerator)?;
        let devices: IMMNotificationClient = DeviceEvents(Arc::clone(&callback)).into();
        // SAFETY: the client stays alive until `drop` unregisters it.
        unsafe { enumerator.RegisterEndpointNotificationCallback(&devices) }?;
        let mut watcher = Self {
            enumerator,
            devices,
            volume: None,
        };
        // Without any output there is no volume to follow, but one may be connected later.
        if let Ok(endpoint) = master_endpoint() {
            let events: IAudioEndpointVolumeCallback = VolumeEvents(Arc::clone(&callback)).into();
            // SAFETY: the callback stays alive until `drop` unregisters it.
            unsafe { endpoint.RegisterControlChangeNotify(&events) }?;
            watcher.volume = Some((endpoint, events));
            callback(AudioChange::Master(master()?));
        }
        Ok(watcher)
    }
}

impl Drop for AudioWatcher {
    fn drop(&mut self) {
        // Both calls fail only when Windows has already forgotten the callback.
        if let Some((endpoint, events)) = &self.volume {
            // SAFETY: the callback was registered on this endpoint.
            let _forgotten = unsafe { endpoint.UnregisterControlChangeNotify(events) };
        }
        // SAFETY: the client was registered on this enumerator.
        let _forgotten = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.devices)
        };
    }
}

struct VolumeEvents(Callback);

implement_decl! {
    impl VolumeEvents as VolumeEvents_Impl: [IAudioEndpointVolumeCallback]
}

impl IAudioEndpointVolumeCallback_Impl for VolumeEvents_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        // SAFETY: Windows passes null or a structure that lives until this method returns.
        if let Some(data) = unsafe { data.as_ref() } {
            (self.0)(AudioChange::Master(Level {
                volume: Volume::new(data.fMasterVolume),
                mute: data.bMuted.as_bool().into(),
            }));
        }
        Ok(())
    }
}

struct DeviceEvents(Callback);

implement_decl! {
    impl DeviceEvents as DeviceEvents_Impl: [IMMNotificationClient]
}

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(
        &self,
        _device: &PCWSTR,
        _state: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        (self.0)(AudioChange::Devices);
        Ok(())
    }

    fn OnDeviceAdded(&self, _device: &PCWSTR) -> windows::core::Result<()> {
        (self.0)(AudioChange::Devices);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _device: &PCWSTR) -> windows::core::Result<()> {
        (self.0)(AudioChange::Devices);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        role: ERole,
        _device: &PCWSTR,
    ) -> windows::core::Result<()> {
        // Windows calls this once for each role: one is enough.
        if role == eMultimedia {
            (self.0)(AudioChange::Devices);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _device: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn the_current_volume_is_reported_at_the_start() -> Result<()> {
        let (sender, changes) = mpsc::channel();
        let _watcher = AudioWatcher::start(move |change| {
            // Sending fails only once the test has ended.
            let _ended = sender.send(change);
        })?;
        if let Ok(level) = master() {
            assert_eq!(changes.try_recv(), Ok(AudioChange::Master(level)));
        }
        Ok(())
    }
}
