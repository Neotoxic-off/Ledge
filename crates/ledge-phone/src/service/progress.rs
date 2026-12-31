//! Tells how much of a file has arrived, without flooding the application.

use std::io::{self, Read};
use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_millis(500);

/// Passes a reader through and reports the bytes it gave: at the start, then at most twice a second, then at the end.
pub(super) struct Watched<R, F> {
    source: R,
    size: u64,
    received: u64,
    reported_at: Instant,
    report: F,
}

impl<R: Read, F: Fn(u64)> Watched<R, F> {
    pub(super) fn new(source: R, size: u64, report: F) -> Self {
        report(0);
        Self {
            source,
            size,
            received: 0,
            reported_at: Instant::now(),
            report,
        }
    }
}

impl<R: Read, F: Fn(u64)> Read for Watched<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(buffer)?;
        self.received += count as u64;
        let is_last = count > 0 && self.received >= self.size;
        if is_last || self.reported_at.elapsed() >= PERIOD {
            self.reported_at = Instant::now();
            (self.report)(self.received.min(self.size));
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn the_start_and_the_end_are_always_told() -> io::Result<()> {
        let told = RefCell::new(Vec::new());
        let watched = Watched::new(&[7_u8; 100][..], 100, |count| told.borrow_mut().push(count));
        io::copy(&mut watched.take(100), &mut io::sink())?;
        let told = told.into_inner();
        assert_eq!((told.first(), told.last()), (Some(&0), Some(&100)));
        Ok(())
    }
}
