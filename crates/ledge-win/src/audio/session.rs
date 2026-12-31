//! The volume of each program that plays sound on the default device.

use std::{path::PathBuf, ptr};

use windows::{
    Win32::{
        Foundation::S_OK,
        Media::Audio::{
            AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
            ISimpleAudioVolume,
        },
    },
    core::Interface,
};

use super::{
    device::{activate, default_device},
    volume::{Level, Mute, Volume},
};
use crate::{
    Error, Result,
    interop::take_string,
    process::{Process, ProcessId},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionOwner {
    /// The sounds of Windows itself.
    System,
    Process {
        id: ProcessId,
        /// `None` when Windows protects the process.
        program: Option<PathBuf>,
    },
}

/// The sound of one program. A program can have several sessions and several processes.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSession {
    pub owner: SessionOwner,
    /// The name the program gave, often empty.
    pub name: String,
    pub level: Level,
}

/// Lists the programs that play, or recently played, on the default device.
///
/// # Errors
/// Fails when no device can play sound.
pub fn sessions() -> Result<Vec<AudioSession>> {
    // A session can end while it is described: it is then left out.
    let controls = controls()?;
    Ok(controls
        .iter()
        .filter_map(|control| describe(control).ok())
        .collect())
}

/// Sets the volume of every session of a process.
///
/// # Errors
/// Fails when the process plays no sound.
pub fn set_process_volume(process: ProcessId, volume: Volume) -> Result<()> {
    for session in volumes_of(process)? {
        write_volume(&session, volume)?;
    }
    Ok(())
}

/// Makes a process louder by `step`, or quieter when it is negative. Returns its new volume.
///
/// # Errors
/// Fails when the process plays no sound.
pub fn change_process_volume(process: ProcessId, step: f32) -> Result<Volume> {
    let sessions = volumes_of(process)?;
    let first = sessions.first().ok_or(Error::NoAudioSession(process.0))?;
    let volume = read_level(first)?.volume.changed_by(step);
    for session in &sessions {
        write_volume(session, volume)?;
    }
    Ok(volume)
}

/// Mutes or unmutes every session of a process.
///
/// # Errors
/// Fails when the process plays no sound.
pub fn set_process_mute(process: ProcessId, mute: Mute) -> Result<()> {
    for session in volumes_of(process)? {
        // SAFETY: a null context is allowed.
        unsafe { session.SetMute(mute == Mute::Muted, ptr::null()) }?;
    }
    Ok(())
}

fn controls() -> Result<Vec<IAudioSessionControl2>> {
    let manager: IAudioSessionManager2 = activate(&default_device()?)?;
    // SAFETY: takes no argument.
    let sessions = unsafe { manager.GetSessionEnumerator() }?;
    // SAFETY: only reads.
    let count = unsafe { sessions.GetCount() }?;
    (0..count)
        .map(|index| {
            // SAFETY: takes no pointer; a wrong index makes the call fail.
            let control = unsafe { sessions.GetSession(index) }?;
            Ok(control.cast()?)
        })
        .collect()
}

fn volumes_of(process: ProcessId) -> Result<Vec<ISimpleAudioVolume>> {
    let volumes = controls()?
        .into_iter()
        .filter(|control| !is_system(control) && process_of(control).ok() == Some(process))
        .map(|control| Ok(control.cast()?))
        .collect::<Result<Vec<_>>>()?;
    if volumes.is_empty() {
        return Err(Error::NoAudioSession(process.0));
    }
    Ok(volumes)
}

fn describe(control: &IAudioSessionControl2) -> Result<AudioSession> {
    // SAFETY: only reads.
    if unsafe { control.GetState() }? == AudioSessionStateExpired {
        return Err(Error::NoAudioSession(process_of(control)?.0));
    }
    // SAFETY: the returned string is freed by `take_string`.
    let name = take_string(unsafe { control.GetDisplayName() }?);
    Ok(AudioSession {
        owner: owner_of(control)?,
        name,
        level: read_level(&control.cast()?)?,
    })
}

fn owner_of(control: &IAudioSessionControl2) -> Result<SessionOwner> {
    if is_system(control) {
        return Ok(SessionOwner::System);
    }
    let id = process_of(control)?;
    let program = Process::open(id).ok().and_then(|process| process.path());
    Ok(SessionOwner::Process { id, program })
}

fn is_system(control: &IAudioSessionControl2) -> bool {
    // Any other session answers S_FALSE, which is not an error.
    // SAFETY: only reads.
    let answer = unsafe { control.IsSystemSoundsSession() };
    answer == S_OK
}

fn process_of(control: &IAudioSessionControl2) -> Result<ProcessId> {
    // SAFETY: only reads.
    Ok(ProcessId(unsafe { control.GetProcessId() }?))
}

fn read_level(session: &ISimpleAudioVolume) -> Result<Level> {
    // SAFETY: only reads.
    let volume = unsafe { session.GetMasterVolume() }?;
    // SAFETY: only reads.
    let muted = unsafe { session.GetMute() }?.as_bool();
    Ok(Level {
        volume: Volume::new(volume),
        mute: muted.into(),
    })
}

fn write_volume(session: &ISimpleAudioVolume, volume: Volume) -> Result<()> {
    // SAFETY: a null context is allowed.
    unsafe { session.SetMasterVolume(volume.value(), ptr::null()) }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::{AUDCLNT_SHAREMODE_SHARED, IAudioClient};

    use super::*;
    use crate::{
        audio::visualiser::{CONVERT_FORMAT, capture_format},
        interop::ensure_com,
    };

    /// A silent session of this test program: no other program is touched.
    fn open_own_session() -> Result<IAudioClient> {
        ensure_com()?;
        let client: IAudioClient = activate(&default_device()?)?;
        let format = capture_format();
        let mode = AUDCLNT_SHAREMODE_SHARED;
        // SAFETY: the format is valid and outlives the call.
        unsafe { client.Initialize(mode, CONVERT_FORMAT, 0, 0, &raw const format, None) }?;
        Ok(client)
    }

    #[test]
    fn own_session_is_listed_and_adjusted() -> Result<()> {
        let _client = open_own_session()?;
        let own = ProcessId(std::process::id());
        let level = || -> Result<Level> {
            sessions()?
                .into_iter()
                .find(|session| matches!(&session.owner, SessionOwner::Process { id, .. } if *id == own))
                .map(|session| session.level)
                .ok_or(Error::NoAudioSession(own.0))
        };

        set_process_volume(own, Volume::new(0.5))?;
        assert_eq!(change_process_volume(own, 0.25)?, Volume::new(0.75));
        set_process_mute(own, Mute::Muted)?;
        let muted = Level {
            volume: Volume::new(0.75),
            mute: Mute::Muted,
        };
        assert_eq!(level()?, muted);
        // Windows remembers the level of a program: leave the usual one.
        set_process_mute(own, Mute::Audible)?;
        set_process_volume(own, Volume::FULL)
    }

    #[test]
    fn silent_process_is_reported() {
        let missing = ProcessId(u32::MAX);
        assert!(matches!(
            change_process_volume(missing, 0.1),
            Err(Error::NoAudioSession(u32::MAX))
        ));
    }
}
