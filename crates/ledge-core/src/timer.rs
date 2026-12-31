//! Countdown computed from the instants it is given, so it never drifts.

use std::time::{Duration, Instant};

use crate::fraction::Fraction;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running { ends_at: Instant },
    Paused { remaining: Duration },
}

/// A countdown that runs or waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    total: Duration,
    state: State,
}

/// Longest countdown, which also keeps instants in range.
pub const MAX_DURATION: Duration = Duration::from_secs(100 * HOUR - 1);

impl Timer {
    /// Starts a countdown, capped at [`MAX_DURATION`].
    #[must_use]
    pub fn start(total: Duration, now: Instant) -> Self {
        let total = total.min(MAX_DURATION);
        Self {
            total,
            state: State::Running {
                ends_at: now + total,
            },
        }
    }

    pub fn pause(&mut self, now: Instant) {
        self.state = State::Paused {
            remaining: self.remaining(now),
        };
    }

    pub fn resume(&mut self, now: Instant) {
        if let State::Paused { remaining } = self.state {
            self.state = State::Running {
                ends_at: now + remaining,
            };
        }
    }

    #[must_use]
    pub fn remaining(&self, now: Instant) -> Duration {
        match self.state {
            State::Running { ends_at } => ends_at.saturating_duration_since(now),
            State::Paused { remaining } => remaining,
        }
    }

    #[must_use]
    pub const fn total(&self) -> Duration {
        self.total
    }

    #[must_use]
    pub const fn is_paused(&self) -> bool {
        matches!(self.state, State::Paused { .. })
    }

    #[must_use]
    pub fn is_finished(&self, now: Instant) -> bool {
        self.remaining(now).is_zero()
    }

    /// Elapsed part of the countdown.
    #[must_use]
    pub fn progress(&self, now: Instant) -> Fraction {
        if self.total.is_zero() {
            return Fraction::ONE;
        }
        Fraction::clamped(1.0 - self.remaining(now).div_duration_f64(self.total))
    }
}

/// `4:05` or `1:02:03`, rounded up so that `0:00` means finished.
#[must_use]
pub fn format_remaining(remaining: Duration) -> String {
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    let (hours, minutes, seconds) = (seconds / HOUR, seconds / MINUTE % 60, seconds % MINUTE);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn countdown_pauses_resumes_and_finishes() {
        let start = Instant::now();
        let mut timer = Timer::start(secs(100), start);
        assert_eq!(timer.remaining(start + secs(30)), secs(70));
        timer.pause(start + secs(40));
        assert!(timer.is_paused());
        assert_eq!(timer.remaining(start + secs(500)), secs(60));
        assert!((timer.progress(start + secs(500)).get() - 0.4).abs() < 1e-6);
        timer.resume(start + secs(500));
        timer.resume(start + secs(510));
        assert_eq!(timer.remaining(start + secs(520)), secs(40));
        assert!(!timer.is_finished(start + secs(559)));
        assert!(timer.is_finished(start + secs(560)));
        assert_eq!(timer.total(), secs(100));
    }

    #[test]
    fn extreme_durations_are_safe() {
        let now = Instant::now();
        assert_eq!(
            Timer::start(Duration::MAX, now).remaining(now),
            MAX_DURATION
        );
        let empty = Timer::start(Duration::ZERO, now);
        assert!(empty.is_finished(now));
        assert_eq!(empty.progress(now), Fraction::ONE);
    }

    #[test]
    fn format_remaining_rounds_up() {
        let cases = [
            (0, "0:00"),
            (1, "0:01"),
            (245_000, "4:05"),
            (244_001, "4:05"),
            (3_723_000, "1:02:03"),
        ];
        for (millis, expected) in cases {
            assert_eq!(format_remaining(Duration::from_millis(millis)), expected);
        }
    }
}
