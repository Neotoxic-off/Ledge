//! The timer and what rings. Alarms themselves are items of the agenda.

mod alarms;
mod view;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::timer::{Timer, format_remaining};
use ledge_win::audio::{Cue, play_cue, stop_cue};

use super::{
    PanelKind,
    outbox::{Outbox, Request},
};
use crate::{
    alarm::Alarm,
    bar::{LivePill, Percent, Picture},
};
pub use view::TimerView;

const DEFAULT_TIME: Duration = Duration::from_mins(5);
/// The sound stops by itself after this; the panel still says what rang.
const LONGEST_RING: Duration = Duration::from_mins(1);
const SECOND: Duration = Duration::from_secs(1);
const TIMER_ICON: char = '\u{E916}';
const PAUSED_ICON: char = '\u{E769}';
const BELL_ICON: char = '\u{EA8F}';
const FIGURE_WIDTH: f32 = 136.0;
const TITLE_WIDTH: f32 = 220.0;

struct Ringing {
    title: String,
    since: Instant,
    is_audible: bool,
}

pub struct Timers {
    timer: Cell<Option<Timer>>,
    /// The time to start with, as last chosen.
    chosen: Cell<Duration>,
    ringing: RefCell<Option<Ringing>>,
    outbox: Rc<Outbox>,
    alarm: Rc<Alarm>,
}

impl Timers {
    pub fn new(outbox: Rc<Outbox>, alarm: Rc<Alarm>) -> Self {
        Self {
            timer: Cell::new(None),
            chosen: Cell::new(DEFAULT_TIME),
            ringing: RefCell::default(),
            outbox,
            alarm,
        }
    }

    /// The time left, for the panel and for the bar. `None` without a timer.
    pub fn remaining(&self) -> Option<Duration> {
        let timer = self.timer.get()?;
        Some(timer.remaining(Instant::now()))
    }

    pub fn timer(&self) -> Option<Timer> {
        self.timer.get()
    }

    /// What rings, else the time left.
    pub fn pill(&self) -> Option<LivePill> {
        if let Some(title) = self.ringing_title() {
            return Some(LivePill {
                panel: PanelKind::Timer,
                subject: "Ringing",
                picture: Picture::Glyph(BELL_ICON),
                title,
                progress: None,
                width: TITLE_WIDTH,
            });
        }
        Some(countdown_pill(&self.timer.get()?, Instant::now()))
    }

    pub const fn chosen(&self) -> Duration {
        self.chosen.get()
    }

    pub fn count_down(&self, total: Duration) {
        self.chosen.set(total);
        self.set(Some(Timer::start(total, Instant::now())));
    }

    pub fn toggle_pause(&self) {
        let now = Instant::now();
        self.set(self.timer.get().map(|mut timer| {
            if timer.is_paused() {
                timer.resume(now);
            } else {
                timer.pause(now);
            }
            timer
        }));
    }

    pub fn cancel(&self) {
        self.set(None);
    }

    /// Notices the end, or asks to be called again when the figure changes.
    pub fn poll(&self) {
        let is_over = self
            .timer
            .get()
            .is_some_and(|timer| timer.is_finished(Instant::now()));
        if is_over {
            self.set(None);
            self.ring("Time is up".to_owned());
        } else {
            self.plan_tick();
        }
    }

    /// Rings until [`Timers::silence`], and shows the panel.
    pub fn ring(&self, title: String) {
        if let Err(error) = play_cue(Cue::Alarm) {
            eprintln!("ledge: cannot play the sound of an alarm: {error}");
        }
        self.ringing.replace(Some(Ringing {
            title,
            since: Instant::now(),
            is_audible: true,
        }));
        self.outbox.push(Request::Show(PanelKind::Timer));
    }

    /// What rings, or rang and was not stopped.
    pub fn ringing_title(&self) -> Option<String> {
        let ringing = self.ringing.borrow();
        ringing.as_ref().map(|ringing| ringing.title.clone())
    }

    pub fn silence(&self) {
        if self
            .ringing
            .take()
            .is_some_and(|ringing| ringing.is_audible)
        {
            stop_cue();
        }
    }

    /// Stops a sound that nobody hears.
    pub fn limit_ringing(&self) {
        if let Some(ringing) = self.ringing.borrow_mut().as_mut()
            && ringing.is_audible
            && ringing.since.elapsed() >= LONGEST_RING
        {
            ringing.is_audible = false;
            stop_cue();
        }
    }

    fn set(&self, timer: Option<Timer>) {
        self.timer.set(timer);
        self.plan_tick();
    }

    fn plan_tick(&self) {
        if let Some(timer) = self.timer.get().filter(|timer| !timer.is_paused()) {
            let now = Instant::now();
            let delay = until_next_second(timer.remaining(now));
            self.alarm.ring_at(now + delay);
        }
    }
}

fn countdown_pill(timer: &Timer, now: Instant) -> LivePill {
    let (subject, glyph) = if timer.is_paused() {
        ("Timer, paused", PAUSED_ICON)
    } else {
        ("Timer", TIMER_ICON)
    };
    LivePill {
        panel: PanelKind::Timer,
        subject,
        picture: Picture::Glyph(glyph),
        title: format_remaining(timer.remaining(now)),
        progress: Some(Percent::of(timer.progress(now).get())),
        width: FIGURE_WIDTH,
    }
}

/// The figure is rounded up, so it changes when a whole second is left.
fn until_next_second(remaining: Duration) -> Duration {
    let part = Duration::from_nanos(u64::from(remaining.subsec_nanos()));
    if part.is_zero() {
        SECOND.min(remaining)
    } else {
        part
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_shows_the_time_left_and_a_pause() {
        let now = Instant::now();
        let mut timer = Timer::start(Duration::from_secs(100), now);
        let later = now + Duration::from_secs(25);
        let pill = countdown_pill(&timer, later);
        assert_eq!((pill.title.as_str(), pill.subject), ("1:15", "Timer"));
        assert_eq!(pill.progress.map(Percent::get), Some(25));
        timer.pause(later);
        assert_eq!(countdown_pill(&timer, later).subject, "Timer, paused");
    }

    #[test]
    fn ticks_fall_on_whole_seconds() {
        let cases = [(4300, 300), (4000, 1000), (200, 200), (0, 0)];
        for (remaining, expected) in cases {
            assert_eq!(
                until_next_second(Duration::from_millis(remaining)),
                Duration::from_millis(expected)
            );
        }
    }
}
