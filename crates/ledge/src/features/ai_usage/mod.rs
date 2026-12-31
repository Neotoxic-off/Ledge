//! The use of Claude Code, from its files on this PC. Nothing is read before the panel opens, and nothing is sent.

mod view;
mod worker;

use std::cell::Cell;

use ledge_win::shell::Waker;

use crate::worker::Worker;
pub use view::AiUsageView;
use worker::{Reading, run};

pub struct AiUsage {
    /// `None` until the first reading ends.
    reading: Cell<Option<Reading>>,
    worker: Worker<(), Reading>,
    revision: Cell<u32>,
}

impl AiUsage {
    pub fn start(waker: Waker) -> Self {
        Self {
            reading: Cell::default(),
            worker: Worker::start("ai usage", waker, run),
            revision: Cell::new(0),
        }
    }

    /// Takes what the worker reported.
    pub fn poll(&self) {
        if let Some(reading) = self.worker.updates().last() {
            self.reading.set(Some(reading));
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    fn read(&self) {
        if !self.worker.send(()) {
            eprintln!("ledge: the thread of the AI usage has stopped");
        }
    }

    const fn reading(&self) -> Option<Reading> {
        self.reading.get()
    }
}
