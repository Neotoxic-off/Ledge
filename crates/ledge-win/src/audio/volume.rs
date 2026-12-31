//! Volume levels, and the master volume of the default device.

use std::ptr;

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;

use super::device::{activate, default_device};
use crate::Result;

/// A volume from 0 (silent) to 1 (full).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Volume(f32);

impl Volume {
    pub const SILENT: Self = Self(0.0);
    pub const FULL: Self = Self(1.0);

    /// Values outside the range are brought back into it.
    #[must_use]
    pub fn new(value: f32) -> Self {
        // `clamp` keeps NaN, which Windows would refuse.
        if value.is_nan() {
            return Self::SILENT;
        }
        Self(value.clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn value(self) -> f32 {
        self.0
    }

    /// Louder by `step`, or quieter when it is negative.
    #[must_use]
    pub fn changed_by(self, step: f32) -> Self {
        Self::new(self.0 + step)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mute {
    Muted,
    Audible,
}

impl From<bool> for Mute {
    fn from(muted: bool) -> Self {
        if muted { Self::Muted } else { Self::Audible }
    }
}

/// What a volume slider shows. A muted source keeps its volume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub volume: Volume,
    pub mute: Mute,
}

/// The volume of the default device.
///
/// # Errors
/// Fails when no device can play sound.
pub fn master() -> Result<Level> {
    let endpoint = master_endpoint()?;
    // SAFETY: only reads.
    let volume = unsafe { endpoint.GetMasterVolumeLevelScalar() }?;
    // SAFETY: only reads.
    let muted = unsafe { endpoint.GetMute() }?.as_bool();
    Ok(Level {
        volume: Volume::new(volume),
        mute: muted.into(),
    })
}

/// Changes the volume of the default device.
///
/// # Errors
/// Fails when no device can play sound.
pub fn set_master_volume(volume: Volume) -> Result<()> {
    let endpoint = master_endpoint()?;
    // SAFETY: a null context is allowed.
    unsafe { endpoint.SetMasterVolumeLevelScalar(volume.0, ptr::null()) }?;
    Ok(())
}

/// Mutes or unmutes the default device.
///
/// # Errors
/// Fails when no device can play sound.
pub fn set_master_mute(mute: Mute) -> Result<()> {
    let endpoint = master_endpoint()?;
    // SAFETY: a null context is allowed.
    unsafe { endpoint.SetMute(mute == Mute::Muted, ptr::null()) }?;
    Ok(())
}

pub(super) fn master_endpoint() -> Result<IAudioEndpointVolume> {
    activate(&default_device()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_stays_between_silent_and_full() {
        let cases = [
            (0.5, 0.25, 0.75),
            (0.9, 0.25, 1.0),
            (0.1, -0.25, 0.0),
            (f32::NAN, 0.0, 0.0),
            (f32::INFINITY, 0.0, 1.0),
        ];
        for (start, step, expected) in cases {
            assert_eq!(Volume::new(start).changed_by(step), Volume(expected));
        }
    }

    #[test]
    fn writing_the_current_master_level_changes_nothing() -> Result<()> {
        let before = master()?;
        set_master_volume(before.volume)?;
        set_master_mute(before.mute)?;
        assert_eq!(master()?, before);
        Ok(())
    }
}
