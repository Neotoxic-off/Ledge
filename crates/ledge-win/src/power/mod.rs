//! Battery, power mode, and the ways to leave the PC.

mod choice;
mod devices;
mod mode;
mod session;

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub use choice::{PowerChoice, choice, choose};
pub use devices::{DeviceBattery, device_batteries};
pub use mode::{PowerMode, mode};
pub use session::{lock, restart, shut_down, sign_out, sleep};

use crate::Result;

const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;
const PLUGGED_IN: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Mains,
    Battery,
}

/// A charge from 0 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percent(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub charge: Percent,
    pub source: PowerSource,
}

/// The battery of the PC, or `None` when it has none or does not know its charge.
///
/// # Errors
/// Fails when Windows cannot read the power status.
pub fn battery() -> Result<Option<Battery>> {
    Ok(describe(status()?))
}

fn status() -> Result<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` outlives the call, which only writes to it.
    unsafe { GetSystemPowerStatus(&raw mut status) }?;
    Ok(status)
}

const fn source(status: SYSTEM_POWER_STATUS) -> PowerSource {
    if status.ACLineStatus == PLUGGED_IN {
        PowerSource::Mains
    } else {
        PowerSource::Battery
    }
}

fn describe(status: SYSTEM_POWER_STATUS) -> Option<Battery> {
    let is_missing = status.BatteryFlag == UNKNOWN || status.BatteryFlag & NO_BATTERY != 0;
    if is_missing || status.BatteryLifePercent == UNKNOWN {
        return None;
    }
    Some(Battery {
        charge: Percent(status.BatteryLifePercent.min(100)),
        source: source(status),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_unknown_battery_is_none() {
        let status = |flag, percent| SYSTEM_POWER_STATUS {
            ACLineStatus: PLUGGED_IN,
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            ..Default::default()
        };
        assert_eq!(describe(status(NO_BATTERY, 50)), None);
        assert_eq!(describe(status(UNKNOWN, 50)), None);
        assert_eq!(describe(status(0, UNKNOWN)), None);
        let expected = Battery {
            charge: Percent(80),
            source: PowerSource::Mains,
        };
        assert_eq!(describe(status(8, 80)), Some(expected));
    }
}
