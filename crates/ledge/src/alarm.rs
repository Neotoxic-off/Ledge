//! Wakes the interface at a given time. Without one, its thread sleeps.

use std::{cell::RefCell, collections::BTreeSet, sync::mpsc::Receiver, time::Instant};

use ledge_win::shell::Waker;

use crate::worker::{Reporter, Wake, Worker, wait};

struct Rang;

pub struct Alarm {
    worker: Worker<Instant, Rang>,
    /// Those still to come. The same one is asked for at every event.
    asked: RefCell<BTreeSet<Instant>>,
}

impl Alarm {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("alarm", waker, run),
            asked: RefCell::default(),
        }
    }

    pub fn ring_at(&self, due: Instant) {
        self.worker.updates().for_each(drop);
        let mut asked = self.asked.borrow_mut();
        asked.retain(|known| *known > Instant::now());
        if asked.insert(due) {
            self.worker.request(due);
        }
    }
}

fn run(requests: &Receiver<Instant>, reporter: &Reporter<Rang>) {
    let mut waiting = BTreeSet::new();
    loop {
        let now = Instant::now();
        if take_due(&mut waiting, now) && !reporter.report(Rang) {
            return;
        }
        let next = waiting.first();
        let period = next.map(|due: &Instant| due.saturating_duration_since(now));
        match wait(requests, period) {
            Wake::Request(due) => {
                waiting.insert(due);
            }
            Wake::Timeout => {}
            Wake::Closed => return,
        }
    }
}

/// Removes what is over. Returns whether there was something.
fn take_due(waiting: &mut BTreeSet<Instant>, now: Instant) -> bool {
    let before = waiting.len();
    waiting.retain(|due| *due > now);
    waiting.len() < before
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn an_alarm_rings_once_when_its_time_comes() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let mut waiting = BTreeSet::from([now, later]);
        assert!(take_due(&mut waiting, now));
        assert!(!take_due(&mut waiting, now));
        assert!(take_due(&mut waiting, later));
        assert!(waiting.is_empty());
    }
}
