//! Asks twice before the PC restarts or shuts down.

use std::time::{Duration, Instant};

use super::Exit;

/// A double click must not answer the question that its first click asked.
const SETTLE: Duration = Duration::from_millis(700);

/// The question that is open, if any.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Confirmation(Option<(Exit, Instant)>);

/// What the click meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Asked,
    TooSoon,
    Leave(Exit),
}

impl Confirmation {
    pub fn choose(&mut self, exit: Exit, now: Instant) -> Answer {
        match self.0 {
            Some((asked, _)) if asked != exit && exit.must_confirm() => self.ask(exit, now),
            Some((_, since)) if exit.must_confirm() => {
                if now.duration_since(since) < SETTLE {
                    return Answer::TooSoon;
                }
                self.cancel();
                Answer::Leave(exit)
            }
            None if exit.must_confirm() => self.ask(exit, now),
            _ => Answer::Leave(exit),
        }
    }

    pub const fn cancel(&mut self) {
        self.0 = None;
    }

    pub fn is_about(self, exit: Exit) -> bool {
        self.0.is_some_and(|(asked, _)| asked == exit)
    }

    const fn ask(&mut self, exit: Exit, now: Instant) -> Answer {
        self.0 = Some((exit, now));
        Answer::Asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shut_down_needs_two_separate_answers() {
        let start = Instant::now();
        let mut question = Confirmation::default();
        assert_eq!(question.choose(Exit::ShutDown, start), Answer::Asked);
        let double_click = start + Duration::from_millis(200);
        let second = question.choose(Exit::ShutDown, double_click);
        assert_eq!(second, Answer::TooSoon);
        // Another exit asks its own question.
        assert_eq!(
            question.choose(Exit::Restart, start + SETTLE),
            Answer::Asked
        );
        let third = question.choose(Exit::Restart, start + 2 * SETTLE);
        assert_eq!(third, Answer::Leave(Exit::Restart));
        assert_eq!(question, Confirmation::default());
    }

    #[test]
    fn lock_needs_no_question() {
        let answer = Confirmation::default().choose(Exit::Lock, Instant::now());
        assert_eq!(answer, Answer::Leave(Exit::Lock));
    }
}
