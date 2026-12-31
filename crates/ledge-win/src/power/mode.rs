//! The power mode that applies now: the choice of the user, unless Windows has a reason to use another.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        OnceLock,
        atomic::{AtomicI32, Ordering},
    },
};

use windows::Win32::System::Power::{
    EFFECTIVE_POWER_MODE, EFFECTIVE_POWER_MODE_V2, EffectivePowerModeBalanced,
    EffectivePowerModeBatterySaver, EffectivePowerModeBetterBattery, EffectivePowerModeGameMode,
    EffectivePowerModeHighPerformance, EffectivePowerModeMaxPerformance,
    PowerRegisterForEffectivePowerModeNotifications,
};

use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerMode {
    BatterySaver,
    BetterBattery,
    Balanced,
    HighPerformance,
    BestPerformance,
    Game,
}

const NOT_REPORTED: i32 = -1;
static LATEST: AtomicI32 = AtomicI32::new(NOT_REPORTED);

/// The current mode, or `None` until Windows has reported it, just after the first call.
///
/// # Errors
/// Fails when Windows refuses the subscription.
pub fn mode() -> Result<Option<PowerMode>> {
    static SUBSCRIPTION: OnceLock<windows::core::Result<()>> = OnceLock::new();
    SUBSCRIPTION.get_or_init(subscribe).clone()?;
    Ok(describe(EFFECTIVE_POWER_MODE(
        LATEST.load(Ordering::Relaxed),
    )))
}

/// Kept until Ledge closes: Windows calls back only when the mode changes.
fn subscribe() -> windows::core::Result<()> {
    let mut registration: *mut c_void = ptr::null_mut();
    // SAFETY: `on_change` uses no context and is never unloaded; `registration` outlives the call.
    unsafe {
        PowerRegisterForEffectivePowerModeNotifications(
            EFFECTIVE_POWER_MODE_V2,
            Some(on_change),
            None,
            &raw mut registration,
        )
    }
}

extern "system" fn on_change(mode: EFFECTIVE_POWER_MODE, _context: *const c_void) {
    LATEST.store(mode.0, Ordering::Relaxed);
}

fn describe(mode: EFFECTIVE_POWER_MODE) -> Option<PowerMode> {
    [
        (EffectivePowerModeBatterySaver, PowerMode::BatterySaver),
        (EffectivePowerModeBetterBattery, PowerMode::BetterBattery),
        (EffectivePowerModeBalanced, PowerMode::Balanced),
        (
            EffectivePowerModeHighPerformance,
            PowerMode::HighPerformance,
        ),
        (EffectivePowerModeMaxPerformance, PowerMode::BestPerformance),
        (EffectivePowerModeGameMode, PowerMode::Game),
    ]
    .into_iter()
    .find_map(|(value, named)| (value == mode).then_some(named))
}
