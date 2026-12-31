//! How busy the PC is.

use std::time::Duration;

use windows::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

use crate::Result;

/// The time since Windows started.
#[must_use]
pub fn uptime() -> Duration {
    // SAFETY: takes no argument and only reads.
    Duration::from_millis(unsafe { GetTickCount64() })
}

/// The time that all processors spent since the PC started, in units of 100 nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessorTimes {
    pub idle: u64,
    /// Idle time included.
    pub total: u64,
}

impl ProcessorTimes {
    /// The busy and the whole time since an earlier reading.
    #[must_use]
    pub const fn since(self, earlier: Self) -> (u64, u64) {
        let total = self.total.saturating_sub(earlier.total);
        let idle = self.idle.saturating_sub(earlier.idle);
        (total.saturating_sub(idle), total)
    }
}

/// Memory of the PC, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUse {
    pub used: u64,
    pub total: u64,
}

/// # Errors
/// Fails when Windows does not give the times.
pub fn processor_times() -> Result<ProcessorTimes> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: the three times outlive the call.
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )?;
    }
    Ok(ProcessorTimes {
        idle: ticks(idle),
        // The time of the kernel includes the idle time.
        total: ticks(kernel).saturating_add(ticks(user)),
    })
}

/// # Errors
/// Fails when Windows does not describe the memory.
pub fn memory() -> Result<MemoryUse> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).unwrap_or(0),
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: the structure knows its size and outlives the call.
    unsafe { GlobalMemoryStatusEx(&raw mut status)? };
    Ok(MemoryUse {
        used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        total: status.ullTotalPhys,
    })
}

pub(crate) fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_time_is_what_is_not_idle() {
        let times = |idle, total| ProcessorTimes { idle, total };
        assert_eq!(times(70, 200).since(times(10, 100)), (40, 100));
        assert_eq!(times(10, 100).since(times(70, 200)), (0, 0));
    }

    #[test]
    fn this_pc_uses_part_of_its_memory() -> Result<()> {
        let memory = memory()?;
        assert!(0 < memory.used && memory.used < memory.total);
        Ok(())
    }

    #[test]
    fn this_pc_counts_its_time() -> Result<()> {
        let times = processor_times()?;
        assert!(times.idle <= times.total && times.total > 0);
        Ok(())
    }
}
