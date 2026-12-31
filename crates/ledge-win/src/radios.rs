//! Turns Wi-Fi, Bluetooth and the other radios on and off. These calls wait: use them from a worker thread.

use serde::{Deserialize, Serialize};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

use crate::{Error, Result, interop::ensure_com};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wireless {
    WiFi,
    Bluetooth,
}

impl Wireless {
    const fn kind(self) -> RadioKind {
        match self {
            Self::WiFi => RadioKind::WiFi,
            Self::Bluetooth => RadioKind::Bluetooth,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioPower {
    On,
    Off,
    /// Turned off by a hardware switch or an administrator: Ledge cannot turn it on.
    Locked,
}

/// The name that Windows gives to a radio. It tells two adapters of the same kind apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioName(String);

/// `None` when the PC has no such radio.
///
/// # Errors
/// Fails when the radio service does not run.
pub fn state(wireless: Wireless) -> Result<Option<RadioPower>> {
    let Some(radio) = find(wireless)? else {
        return Ok(None);
    };
    Ok(match radio.State()? {
        RadioState::On => Some(RadioPower::On),
        RadioState::Off => Some(RadioPower::Off),
        _ => Some(RadioPower::Locked),
    })
}

/// Turns a radio on when it is off, and off when it is on.
///
/// # Errors
/// Fails when the user, the PC or an administrator does not allow it.
pub fn toggle(wireless: Wireless) -> Result<()> {
    let radio = find(wireless)?.ok_or(Error::NoRadio)?;
    let wanted = match radio.State()? {
        RadioState::On => RadioState::Off,
        _ => RadioState::On,
    };
    allowed(Radio::RequestAccessAsync()?.join()?)?;
    set(&radio, wanted)
}

/// The radios that are on, of every kind: Wi-Fi, Bluetooth, mobile network.
///
/// # Errors
/// Fails when the radio service does not run.
pub fn lit() -> Result<Vec<RadioName>> {
    let mut names = Vec::new();
    for radio in all()? {
        if radio.State()? == RadioState::On {
            names.push(RadioName(radio.Name()?.to_string_lossy()));
        }
    }
    Ok(names)
}

/// Turns on the named radios, and leaves the others alone.
///
/// # Errors
/// Fails when the user, the PC or an administrator does not allow it. The other named radios are
/// turned on all the same.
pub fn turn_on(names: &[RadioName]) -> Result<()> {
    switch(names, RadioState::On)
}

/// Turns off the named radios, and leaves the others alone.
///
/// # Errors
/// Fails like [`turn_on`].
pub fn turn_off(names: &[RadioName]) -> Result<()> {
    switch(names, RadioState::Off)
}

fn switch(names: &[RadioName], wanted: RadioState) -> Result<()> {
    let radios = all()?;
    allowed(Radio::RequestAccessAsync()?.join()?)?;
    let mut outcome = Ok(());
    for radio in radios {
        let name = RadioName(radio.Name()?.to_string_lossy());
        if names.contains(&name) {
            outcome = outcome.and(set(&radio, wanted));
        }
    }
    outcome
}

fn set(radio: &Radio, wanted: RadioState) -> Result<()> {
    allowed(radio.SetStateAsync(wanted)?.join()?)
}

fn allowed(status: RadioAccessStatus) -> Result<()> {
    if status == RadioAccessStatus::Allowed {
        Ok(())
    } else {
        Err(Error::RadioAccess)
    }
}

fn find(wireless: Wireless) -> Result<Option<Radio>> {
    Ok(all()?
        .into_iter()
        .find(|radio| radio.Kind().is_ok_and(|kind| kind == wireless.kind())))
}

fn all() -> Result<Vec<Radio>> {
    ensure_com()?;
    Ok(Radio::GetRadiosAsync()?.join()?.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_readable_without_changing_them() -> Result<()> {
        for wireless in [Wireless::WiFi, Wireless::Bluetooth] {
            assert_eq!(state(wireless)?, state(wireless)?);
        }
        Ok(())
    }
}
