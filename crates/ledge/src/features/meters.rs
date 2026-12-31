//! The load of the PC, read again at each beat of the guardian while the bar shows it.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use ledge_win::load::{self, ProcessorTimes};

use crate::bar::{Form, HISTORY, Meter, Percent};

/// A little less than the time between two beats, so that none is skipped.
const PERIOD: Duration = Duration::from_millis(1500);
const GIBIBYTE: u64 = 1 << 30;

#[derive(Default)]
pub struct Meters {
    latest: Cell<Option<Reading>>,
}

#[derive(Clone, Copy)]
struct Reading {
    taken: Instant,
    /// `None` when Windows does not say.
    times: Option<ProcessorTimes>,
    memory: Percent,
    /// In bytes.
    memory_used: u64,
    /// The latest one is the last.
    processor: [Percent; HISTORY],
}

impl Meters {
    pub fn memory(&self) -> Meter {
        let reading = self.read();
        Meter {
            name: "Memory",
            sign: '\u{EEA0}',
            load: reading.memory,
            form: Form::Ring(gigabytes(reading.memory_used)),
        }
    }

    pub fn processor(&self) -> Meter {
        let history = self.read().processor;
        Meter {
            name: "Processor",
            sign: '\u{E950}',
            load: history[HISTORY - 1],
            form: Form::Trace(history),
        }
    }

    /// Both meters share a reading, so they change together.
    fn read(&self) -> Reading {
        let now = Instant::now();
        let known = self.latest.get();
        let reading = known
            .filter(|reading| now < reading.taken + PERIOD)
            .unwrap_or_else(|| take(known, now));
        self.latest.set(Some(reading));
        reading
    }
}

fn take(earlier: Option<Reading>, now: Instant) -> Reading {
    let times = load::processor_times().ok();
    let spent = earlier
        .and_then(|earlier| earlier.times)
        .zip(times)
        .map(|(earlier, latest)| latest.since(earlier));
    let memory = load::memory().map(|memory| (memory.used, memory.total));
    let (used, total) = memory.unwrap_or_default();
    let (busy, all) = spent.unwrap_or_default();
    let mut processor = earlier.map_or_else(|| [Percent::of(0.0); HISTORY], |one| one.processor);
    processor.rotate_left(1);
    processor[HISTORY - 1] = Percent::of_total(busy, all);
    Reading {
        taken: now,
        times,
        memory: Percent::of_total(used, total),
        memory_used: used,
        processor,
    }
}

/// With one decimal.
fn gigabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10) / GIBIBYTE;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_told_with_one_decimal() {
        assert_eq!(gigabytes(0), "0.0 GB");
        assert_eq!(gigabytes(GIBIBYTE * 27 + GIBIBYTE / 2), "27.5 GB");
    }

    #[test]
    fn a_new_reading_pushes_the_others_to_the_left() {
        let now = Instant::now();
        let first = take(None, now);
        let marked = Reading {
            processor: [Percent::of(0.4); HISTORY],
            ..first
        };
        let next = take(Some(marked), now);
        assert_eq!(next.processor[..HISTORY - 1], marked.processor[1..]);
    }
}
