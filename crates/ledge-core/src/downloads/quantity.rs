//! Sizes, speeds and remaining times, and how they are shown.

use std::fmt;
use std::time::Duration;

/// Windows counts in 1024 and writes KB.
const UNIT_STEP: f64 = 1024.0;
const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
/// From here the value would be rounded to 1024 of its unit.
const NEXT_UNIT_FROM: f64 = 1023.5;
/// From here the value would be rounded to 100.0.
const NO_DECIMAL_FROM: f64 = 99.95;
const MINUTE: u64 = 60;

/// Shown as `1.4 GB`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteCount(pub u64);

impl ByteCount {
    /// Exact below 2^53, which is 8 PB.
    pub(super) fn to_f64(self) -> f64 {
        const HALF_RANGE: f64 = 4_294_967_296.0;
        let half = |value: u64| f64::from(u32::try_from(value).unwrap_or(u32::MAX));
        half(self.0 >> 32) * HALF_RANGE + half(self.0 & u64::from(u32::MAX))
    }
}

impl fmt::Display for ByteCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_bytes(f, self.to_f64())
    }
}

/// Shown as `3.2 MB/s`.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct BytesPerSecond(pub f64);

impl BytesPerSecond {
    pub const ZERO: Self = Self(0.0);
}

impl fmt::Display for BytesPerSecond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_bytes(f, self.0)?;
        f.write_str("/s")
    }
}

fn write_bytes(f: &mut fmt::Formatter<'_>, bytes: f64) -> fmt::Result {
    if bytes < UNIT_STEP {
        return write!(f, "{bytes:.0} B");
    }
    let mut value = bytes / UNIT_STEP;
    let mut unit = 0;
    while value >= NEXT_UNIT_FROM && unit + 1 < UNITS.len() {
        value /= UNIT_STEP;
        unit += 1;
    }
    let decimals = usize::from(value < NO_DECIMAL_FROM);
    write!(f, "{value:.decimals$} {}", UNITS[unit])
}

/// `45 s`, `3 min` or `2 h 05 min`
#[must_use]
pub fn format_eta(eta: Duration) -> String {
    let seconds = eta.as_secs();
    let minutes = seconds.div_ceil(MINUTE);
    if seconds < MINUTE {
        format!("{seconds} s")
    } else if minutes < MINUTE {
        format!("{minutes} min")
    } else {
        format!("{} h {:02} min", minutes / MINUTE, minutes % MINUTE)
    }
}
