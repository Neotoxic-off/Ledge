//! Speed that follows the changes without jumping.

use std::time::{Duration, Instant};

use super::quantity::{ByteCount, BytesPerSecond};

/// Time over which the speed is smoothed, in seconds.
const SMOOTHING: f64 = 3.0;
/// Shorter intervals are merged with the next one: they measure noise.
const MIN_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Debug, Clone)]
pub(super) struct SpeedMeter {
    measured_at: Instant,
    measured: ByteCount,
    speed: Option<BytesPerSecond>,
}

impl SpeedMeter {
    pub(super) const fn new(received: ByteCount, now: Instant) -> Self {
        Self {
            measured_at: now,
            measured: received,
            speed: None,
        }
    }

    pub(super) fn record(&mut self, received: ByteCount, now: Instant) {
        let Some(added) = received.0.checked_sub(self.measured.0) else {
            // The download started again.
            *self = Self::new(received, now);
            return;
        };
        let interval = now.saturating_duration_since(self.measured_at);
        if interval < MIN_INTERVAL {
            return;
        }
        let seconds = interval.as_secs_f64();
        let latest = ByteCount(added).to_f64() / seconds;
        let previous = self.speed.map_or(latest, |speed| speed.0);
        let weight = 1.0 - (-seconds / SMOOTHING).exp();
        self.speed = Some(BytesPerSecond(previous + (latest - previous) * weight));
        self.measured_at = now;
        self.measured = received;
    }

    pub(super) fn speed(&self) -> BytesPerSecond {
        self.speed.unwrap_or(BytesPerSecond::ZERO)
    }
}
