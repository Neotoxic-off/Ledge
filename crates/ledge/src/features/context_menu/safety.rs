//! Stops loading the hook when Explorer does not bear it.

use std::time::{Duration, Instant};

/// Explorer that ends this soon after Ledge used it may have ended because of Ledge.
const SOON: Duration = Duration::from_secs(60);
const ALLOWED: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    TryAgain,
    /// The feature must stay off until the user turns it on by hand.
    GiveUp,
}

/// Counts the ends of Explorer that Ledge may have caused.
// shortcut: the count is lost when Ledge closes, save it when Ledge starts again by itself.
#[derive(Debug, Default)]
pub struct CrashWatch {
    last_use: Option<Instant>,
    crashes: u8,
}

impl CrashWatch {
    /// The hook was loaded, or it asked for a menu.
    pub const fn used(&mut self, now: Instant) {
        self.last_use = Some(now);
    }

    pub fn explorer_ended(&mut self, now: Instant) -> Verdict {
        let last_use = self.last_use.take();
        if last_use.is_some_and(|used| now.saturating_duration_since(used) < SOON) {
            self.crashes = self.crashes.saturating_add(1);
        }
        if self.crashes >= ALLOWED {
            Verdict::GiveUp
        } else {
            Verdict::TryAgain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_early_end_gives_up() {
        let start = Instant::now();
        let mut watch = CrashWatch::default();
        watch.used(start);
        assert_eq!(watch.explorer_ended(start + SOON / 2), Verdict::TryAgain);
        watch.used(start + SOON);
        assert_eq!(watch.explorer_ended(start + SOON), Verdict::GiveUp);
    }

    #[test]
    fn a_late_end_is_not_blamed_on_ledge() {
        let start = Instant::now();
        let mut watch = CrashWatch::default();
        for _ in 0..3 {
            watch.used(start);
            assert_eq!(watch.explorer_ended(start + SOON), Verdict::TryAgain);
        }
        assert_eq!(watch.explorer_ended(start), Verdict::TryAgain);
    }
}
