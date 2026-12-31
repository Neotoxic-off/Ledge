//! Progress, speed and remaining time of downloads.

mod quantity;
mod ring;
mod speed;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

pub use quantity::{ByteCount, BytesPerSecond, format_eta};
pub use ring::{Ring, ring};

use crate::fraction::Fraction;
use speed::SpeedMeter;

/// A longer remaining time says nothing useful.
const MAX_ETA: Duration = Duration::from_hours(99);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Active,
    /// It starts by itself later.
    Queued,
    Paused,
    Done,
    Failed,
}

/// Given by the source, unique among the downloads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DownloadId(pub String);

#[derive(Debug, Clone)]
pub struct Download {
    pub id: DownloadId,
    pub name: String,
    pub state: State,
    /// `None` when the source does not say it.
    pub total: Option<ByteCount>,
    received: ByteCount,
    meter: SpeedMeter,
}

impl Download {
    /// A running download that already has `received`.
    #[must_use]
    pub const fn new(
        id: DownloadId,
        name: String,
        total: Option<ByteCount>,
        received: ByteCount,
        now: Instant,
    ) -> Self {
        Self {
            id,
            name,
            state: State::Active,
            total,
            received,
            meter: SpeedMeter::new(received, now),
        }
    }

    /// Records how much has arrived. Call it regularly, even without progress, so that the speed can fall.
    pub fn update(&mut self, received: ByteCount, now: Instant) {
        self.received = received;
        self.meter.record(received, now);
    }

    #[must_use]
    pub const fn received(&self) -> ByteCount {
        self.received
    }

    /// Smoothed speed, 0 when the download is not running.
    #[must_use]
    pub fn speed(&self) -> BytesPerSecond {
        match self.state {
            State::Active => self.meter.speed(),
            State::Queued | State::Paused | State::Done | State::Failed => BytesPerSecond::ZERO,
        }
    }

    /// `None` when the size is unknown.
    #[must_use]
    pub fn progress(&self) -> Option<Fraction> {
        if self.state == State::Done {
            return Some(Fraction::ONE);
        }
        let total = self.total.filter(|total| total.0 > 0)?;
        Some(Fraction::clamped(self.received.to_f64() / total.to_f64()))
    }

    /// Remaining time, or `None` when it is unknown or uselessly long.
    #[must_use]
    pub fn eta(&self) -> Option<Duration> {
        let remaining = ByteCount(self.total?.0.saturating_sub(self.received.0));
        // Without speed the quotient is infinite or undefined, which gives no duration.
        let seconds = remaining.to_f64() / self.speed().0;
        Duration::try_from_secs_f64(seconds)
            .ok()
            .filter(|eta| *eta <= MAX_ETA)
    }
}
