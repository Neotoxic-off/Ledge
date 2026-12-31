//! The load of the PC, read again at each beat of the guardian while the bar shows it.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use ledge_win::load::{self, ProcessorTimes};

use super::PanelKind;
use crate::bar::{LivePill, Percent, Picture};

/// A little less than the time between two beats, so that none is skipped.
const PERIOD: Duration = Duration::from_millis(1500);
const MEMORY_ICON: char = '\u{EEA0}';
const PROCESSOR_ICON: char = '\u{EEA1}';
const WIDTH: f32 = 104.0;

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
    processor: Percent,
}

impl Meters {
    pub fn memory(&self) -> LivePill {
        pill("Memory", MEMORY_ICON, self.read().memory)
    }

    pub fn processor(&self) -> LivePill {
        pill("Processor", PROCESSOR_ICON, self.read().processor)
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
    let percent = |(part, total)| Percent::of_total(part, total);
    Reading {
        taken: now,
        times,
        memory: percent(memory.unwrap_or_default()),
        processor: percent(spent.unwrap_or_default()),
    }
}

fn pill(subject: &'static str, icon: char, load: Percent) -> LivePill {
    LivePill {
        // Never opened: a click on a meter opens the Task Manager.
        panel: PanelKind::QuickSettings,
        subject,
        picture: Picture::Glyph(icon),
        title: format!("{}%", load.get()),
        progress: Some(load),
        width: WIDTH,
    }
}
