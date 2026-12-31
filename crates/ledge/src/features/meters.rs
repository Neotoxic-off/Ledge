//! The load of the PC, read again at each beat of the guardian while the bar shows it.

use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use ledge_win::load::{self, ProcessorTimes, uptime};

use super::{PanelKind, activity::Load};
use crate::bar::{Form, HISTORY, Meter, Percent};

/// A little less than the time between two beats, so that none is skipped.
const PERIOD: Duration = Duration::from_millis(1500);
const MEBIBYTE: u64 = 1 << 20;
const GIBIBYTE: u64 = 1 << 30;

#[derive(Default)]
pub struct Meters {
    latest: RefCell<Option<Reading>>,
}

#[derive(Clone)]
struct Reading {
    taken: Instant,
    /// `None` when Windows does not say.
    times: Option<ProcessorTimes>,
    /// In bytes.
    memory_used: u64,
    memory_total: u64,
    /// The latest one is the last, as for the processor.
    memory: Vec<Percent>,
    processor: Vec<Percent>,
}

impl Meters {
    pub fn memory(&self) -> Meter {
        let reading = self.read();
        Meter {
            panel: PanelKind::Memory,
            name: "Memory",
            sign: '\u{EEA0}',
            load: latest(&reading.memory),
            form: Form::Ring(gigabytes(reading.memory_used)),
        }
    }

    pub fn processor(&self) -> Meter {
        let history = self.read().processor;
        Meter {
            panel: PanelKind::Processor,
            name: "Processor",
            sign: '\u{E950}',
            load: latest(&history),
            form: Form::Trace(history),
        }
    }

    pub fn memory_load(&self) -> Load {
        let reading = self.read();
        let words = [reading.memory_used, reading.memory_total].map(bytes_in_words);
        Load {
            history: reading.memory,
            detail: words.join(" of "),
        }
    }

    pub fn processor_load(&self) -> Load {
        Load {
            history: self.read().processor,
            detail: up_for(uptime()),
        }
    }

    /// Both meters share a reading, so they change together.
    fn read(&self) -> Reading {
        let now = Instant::now();
        let mut known = self.latest.borrow_mut();
        let is_old = |reading: &Reading| now >= reading.taken + PERIOD;
        if known.as_ref().is_none_or(is_old) {
            *known = Some(take(known.take(), now));
        }
        known.clone().unwrap_or_else(|| take(None, now))
    }
}

fn take(earlier: Option<Reading>, now: Instant) -> Reading {
    let times = load::processor_times().ok();
    let spent = earlier
        .as_ref()
        .and_then(|reading| reading.times)
        .zip(times)
        .map(|(before, after)| after.since(before));
    let sizes = load::memory().map(|memory| (memory.used, memory.total));
    let (used, total) = sizes.unwrap_or_default();
    let (memory, processor) = earlier
        .map(|reading| (reading.memory, reading.processor))
        .unwrap_or_default();
    Reading {
        taken: now,
        times,
        memory_used: used,
        memory_total: total,
        memory: pushed(memory, Some(Percent::of_total(used, total))),
        // The first reading has nothing to compare with.
        processor: pushed(
            processor,
            spent.map(|(busy, all)| Percent::of_total(busy, all)),
        ),
    }
}

/// The oldest one leaves once the graph is full.
pub fn pushed<T>(history: Vec<T>, latest: Option<T>) -> Vec<T> {
    let mut next = history;
    next.extend(latest);
    let excess = next.len().saturating_sub(HISTORY);
    next.drain(..excess);
    next
}

/// Nothing is busy before the first reading.
pub fn latest(history: &[Percent]) -> Percent {
    history.last().copied().unwrap_or(Percent::of(0.0))
}

/// In megabytes below one gigabyte.
fn up_for(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match (minutes / (24 * 60), minutes / 60 % 24, minutes % 60) {
        (0, 0, minutes) => format!("Up for {minutes} min"),
        (0, hours, minutes) => format!("Up for {hours} h {minutes} min"),
        (days, hours, _) => format!("Up for {days} d {hours} h"),
    }
}

pub fn bytes_in_words(bytes: u64) -> String {
    if bytes < GIBIBYTE {
        format!("{} MB", bytes / MEBIBYTE)
    } else {
        gigabytes(bytes)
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
    fn the_time_since_the_start_has_two_units_at_most() {
        let told = |minutes: u64| up_for(Duration::from_secs(minutes * 60));
        assert_eq!(told(0), "Up for 0 min");
        assert_eq!(told(60), "Up for 1 h 0 min");
        assert_eq!(told(3 * 24 * 60 + 125), "Up for 3 d 2 h");
    }

    #[test]
    fn memory_is_told_with_one_decimal() {
        assert_eq!(gigabytes(0), "0.0 GB");
        assert_eq!(gigabytes(GIBIBYTE * 27 + GIBIBYTE / 2), "27.5 GB");
    }

    #[test]
    fn small_sizes_are_told_in_megabytes() {
        assert_eq!(bytes_in_words(GIBIBYTE - 1), "1023 MB");
        assert_eq!(bytes_in_words(GIBIBYTE), "1.0 GB");
    }

    #[test]
    fn a_new_reading_pushes_the_oldest_one_out() {
        let few = pushed(vec![Percent::of(0.1)], Some(Percent::of(0.2)));
        assert_eq!(few, [Percent::of(0.1), Percent::of(0.2)]);
        let full = pushed(vec![Percent::of(0.4); HISTORY], Some(Percent::of(0.9)));
        assert_eq!((full.len(), latest(&full)), (HISTORY, Percent::of(0.9)));
        assert_eq!(pushed(Vec::<Percent>::new(), None), []);
    }

    #[test]
    fn the_processor_is_known_from_the_second_reading_on() {
        let first = take(None, Instant::now());
        assert_eq!((first.memory.len(), first.processor.len()), (1, 0));
        let second = take(Some(first), Instant::now());
        assert_eq!((second.memory.len(), second.processor.len()), (2, 1));
    }
}
