//! The brightness of the primary screen, asked over its cable. Each call takes about 50 ms: use them
//! from a worker thread.
// shortcut: screens built into a laptop answer to WMI only, add it when Ledge runs on one.

use windows::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
    },
    Foundation::{HANDLE, POINT},
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
};

use crate::{Error, Result, canvas::whole_pixels};

const FULL_PERCENT: u8 = 100;

/// From 0, the darkest the screen offers, to 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brightness {
    percent: u8,
}

impl Brightness {
    /// Values outside the range are brought back into it.
    #[must_use]
    pub fn new(value: f32) -> Self {
        let percent = whole_pixels(value * f32::from(FULL_PERCENT));
        Self {
            percent: u8::try_from(percent)
                .unwrap_or(FULL_PERCENT)
                .min(FULL_PERCENT),
        }
    }

    #[must_use]
    pub fn value(self) -> f32 {
        f32::from(self.percent) / f32::from(FULL_PERCENT)
    }

    #[must_use]
    pub const fn percent(self) -> u8 {
        self.percent
    }
}

/// # Errors
/// Fails when the screen does not answer, which is usual through some adapters.
pub fn get() -> Result<Brightness> {
    let screens = PhysicalScreens::primary()?;
    let range = screens.range()?;
    Ok(Brightness {
        percent: range.percent(),
    })
}

/// # Errors
/// Fails when the screen does not answer.
pub fn set(brightness: Brightness) -> Result<()> {
    let screens = PhysicalScreens::primary()?;
    let level = screens.range()?.level(brightness);
    // SAFETY: the handle belongs to `screens`, which is live.
    succeeded(unsafe { SetMonitorBrightness(screens.first()?, level) })
}

/// What the screen understands, in units of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Range {
    lowest: u32,
    current: u32,
    highest: u32,
}

impl Range {
    fn percent(self) -> u8 {
        let span = self.highest.saturating_sub(self.lowest).max(1);
        let above = self.current.saturating_sub(self.lowest).min(span);
        let percent = u64::from(above) * u64::from(FULL_PERCENT) / u64::from(span);
        u8::try_from(percent).unwrap_or(FULL_PERCENT)
    }

    fn level(self, brightness: Brightness) -> u32 {
        let span = u64::from(self.highest.saturating_sub(self.lowest));
        let above = span * u64::from(brightness.percent) / u64::from(FULL_PERCENT);
        self.lowest
            .saturating_add(u32::try_from(above).unwrap_or(0))
    }
}

struct PhysicalScreens(Vec<PHYSICAL_MONITOR>);

impl PhysicalScreens {
    fn primary() -> Result<Self> {
        // SAFETY: takes no pointer; the origin is always on the primary screen.
        let screen = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        let mut count = 0_u32;
        // SAFETY: `count` outlives the call, which only writes to it.
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &raw mut count) }?;
        let count = usize::try_from(count).unwrap_or(0);
        let mut screens = vec![PHYSICAL_MONITOR::default(); count];
        // SAFETY: the slice has the length that Windows asked for.
        unsafe { GetPhysicalMonitorsFromHMONITOR(screen, &mut screens) }?;
        Ok(Self(screens))
    }

    fn first(&self) -> Result<HANDLE> {
        let first = self.0.first().ok_or(Error::BrightnessUnsupported)?;
        Ok(first.hPhysicalMonitor)
    }

    fn range(&self) -> Result<Range> {
        let mut range = Range::default();
        let screen = self.first()?;
        // SAFETY: the handle is live, and the three numbers outlive the call.
        succeeded(unsafe {
            GetMonitorBrightness(
                screen,
                &raw mut range.lowest,
                &raw mut range.current,
                &raw mut range.highest,
            )
        })?;
        Ok(range)
    }
}

impl Drop for PhysicalScreens {
    fn drop(&mut self) {
        // SAFETY: the handles are owned by this value and closed only here.
        let _closed = unsafe { DestroyPhysicalMonitors(&self.0) };
    }
}

fn succeeded(status: i32) -> Result<()> {
    if status == 0 {
        Err(Error::BrightnessUnsupported)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_follow_the_range_of_the_screen() {
        let range = Range {
            lowest: 20,
            current: 45,
            highest: 70,
        };
        assert_eq!(range.percent(), 50);
        assert_eq!(range.level(Brightness::new(0.5)), 45);
        assert_eq!(range.level(Brightness::new(7.0)), 70);
        assert_eq!(range.level(Brightness::new(-1.0)), 20);
        assert_eq!(Range::default().percent(), 0);
    }
}
