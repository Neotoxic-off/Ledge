//! The time a banner stays, which stops while the user reads.

use std::time::{Duration, Instant};

const STAY: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    /// What was left when it last started or stopped.
    left: Duration,
    /// `None` while it is stopped.
    since: Option<Instant>,
}

impl Countdown {
    pub const fn start(now: Instant) -> Self {
        Self {
            left: STAY,
            since: Some(now),
        }
    }

    pub fn hold(&mut self, is_held: bool, now: Instant) {
        self.left = self.left_at(now);
        self.since = (!is_held).then_some(now);
    }

    pub fn is_over(self, now: Instant) -> bool {
        self.left_at(now).is_zero()
    }

    /// From 1 to 0.
    pub fn remaining(self, now: Instant) -> f32 {
        self.left_at(now).div_duration_f32(STAY)
    }

    fn left_at(self, now: Instant) -> Duration {
        let spent = self
            .since
            .map_or(Duration::ZERO, |since| now.duration_since(since));
        self.left.saturating_sub(spent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_stops_while_the_banner_is_held() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut countdown = Countdown::start(start);
        assert_eq!(countdown.remaining(after(3)), 0.5);
        countdown.hold(true, after(3));
        assert_eq!(countdown.remaining(after(60)), 0.5);
        countdown.hold(false, after(60));
        assert!(!countdown.is_over(after(62)));
        assert!(countdown.is_over(after(63)));
    }
}
