//! Decides when what the pointer rests on opens, and when it goes away. It knows no window.

use std::time::{Duration, Instant};

/// How long the pointer may be away, for example on its way to what opened.
const GRACE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq)]
enum State<T> {
    Idle,
    Waiting(T, Instant),
    Shown(T),
    /// Still visible until this time.
    Leaving(T, Instant),
    /// The user has dealt with it: it stays closed until the pointer goes elsewhere.
    Dismissed(T),
}

#[derive(Debug)]
pub struct Hover<T> {
    delay: Duration,
    state: State<T>,
}

impl<T: Clone + PartialEq> Hover<T> {
    pub const fn after(delay: Duration) -> Self {
        Self {
            delay,
            state: State::Idle,
        }
    }

    /// The pointer is on `target`, or on nothing that opens. The next target opens at once while
    /// another one is open.
    pub fn point(&mut self, target: Option<T>, now: Instant) {
        self.state = match (self.state.clone(), target) {
            (State::Shown(_) | State::Leaving(..), Some(target)) => State::Shown(target),
            (State::Shown(shown), None) => State::Leaving(shown, now + GRACE),
            (state @ State::Leaving(..), None) => state,
            (State::Waiting(known, due), Some(target)) if known == target => {
                State::Waiting(known, due)
            }
            (State::Dismissed(known), Some(target)) if known == target => State::Dismissed(known),
            (_, Some(target)) => State::Waiting(target, now + self.delay),
            (_, None) => State::Idle,
        };
    }

    /// The pointer is on what opened.
    pub fn hold(&mut self) {
        if let State::Leaving(shown, _) = &self.state {
            self.state = State::Shown(shown.clone());
        }
    }

    pub fn dismiss(&mut self) {
        self.state = match self.state.clone() {
            State::Idle => State::Idle,
            State::Waiting(target, _)
            | State::Shown(target)
            | State::Leaving(target, _)
            | State::Dismissed(target) => State::Dismissed(target),
        };
    }

    pub fn update(&mut self, now: Instant) {
        self.state = match self.state.clone() {
            State::Waiting(target, due) if due <= now => State::Shown(target),
            State::Leaving(_, due) if due <= now => State::Idle,
            state => state,
        };
    }

    pub const fn shown(&self) -> Option<&T> {
        match &self.state {
            State::Shown(target) | State::Leaving(target, _) => Some(target),
            _ => None,
        }
    }

    /// When [`Hover::update`] has something to do.
    pub const fn due(&self) -> Option<Instant> {
        match self.state {
            State::Waiting(_, due) | State::Leaving(_, due) => Some(due),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_millis(450);

    fn shown_at(now: Instant) -> Hover<u8> {
        let mut hover = Hover::after(DELAY);
        hover.point(Some(1), now);
        hover.update(now + DELAY);
        hover
    }

    #[test]
    fn it_opens_after_a_delay_and_the_neighbour_at_once() {
        let now = Instant::now();
        let mut hover = Hover::after(DELAY);
        hover.point(Some(1), now);
        // Moving on the same target does not start again.
        hover.point(Some(1), now + DELAY / 2);
        hover.update(now + DELAY / 2);
        assert_eq!((hover.shown(), hover.due()), (None, Some(now + DELAY)));
        hover.update(now + DELAY);
        assert_eq!(hover.shown(), Some(&1));
        hover.point(Some(2), now + DELAY);
        assert_eq!(hover.shown(), Some(&2));
    }

    #[test]
    fn it_waits_a_little_before_it_leaves() {
        let now = Instant::now();
        let mut hover = shown_at(now);
        let left = now + DELAY;
        hover.point(None, left);
        assert_eq!(hover.shown(), Some(&1));
        hover.hold();
        hover.update(left + GRACE);
        assert_eq!(hover.shown(), Some(&1));
        hover.point(None, left);
        hover.update(left + GRACE);
        assert_eq!(hover.shown(), None);
    }

    #[test]
    fn once_dismissed_it_stays_closed_until_the_pointer_goes_elsewhere() {
        let now = Instant::now();
        let mut hover = shown_at(now);
        hover.dismiss();
        hover.point(Some(1), now);
        hover.update(now + DELAY * 9);
        assert_eq!(hover.shown(), None);
        hover.point(None, now);
        hover.point(Some(1), now);
        hover.update(now + DELAY);
        assert_eq!(hover.shown(), Some(&1));
    }
}
