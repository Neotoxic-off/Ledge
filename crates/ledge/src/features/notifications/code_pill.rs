//! The pill of a login code that just came. The code is secret: it is never written to a log.

use std::time::{Duration, Instant};

use ledge_win::notifications::ToastId;

use super::Notice;
use crate::{
    bar::{LivePill, Picture},
    features::PanelKind,
};

/// Most codes are used within this time.
const LIFETIME: Duration = Duration::from_secs(60);
/// Long enough to read that the code was copied.
const AFTER_COPY: Duration = Duration::from_secs(3);
const WIDTH: f32 = 180.0;
const COPY_ICON: char = '\u{E8C8}';
const DONE_ICON: char = '\u{E73E}';

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Copied,
}

pub struct CodePill {
    notice: Notice,
    state: State,
    until: Instant,
}

impl CodePill {
    pub fn new(notice: Notice, now: Instant) -> Self {
        Self {
            notice,
            state: State::Waiting,
            until: now + LIFETIME,
        }
    }

    pub const fn notice(&self) -> &Notice {
        &self.notice
    }

    pub fn mark_copied(&mut self, id: ToastId, now: Instant) {
        if self.notice.id == id {
            self.state = State::Copied;
            self.until = now + AFTER_COPY;
        }
    }

    /// `None` once its time is over.
    pub fn pill(&self, now: Instant) -> Option<(LivePill, Instant)> {
        let code = self.notice.code.as_ref().filter(|_| now < self.until)?;
        let (icon, title, subject) = match self.state {
            State::Waiting => {
                let title = format!("Copy {}", code.as_str());
                (COPY_ICON, title, "Copy the login code")
            }
            State::Copied => (DONE_ICON, "Copied".to_owned(), "Login code copied"),
        };
        let pill = LivePill {
            panel: PanelKind::Notifications,
            subject,
            picture: Picture::Glyph(icon),
            title,
            progress: None,
            width: WIDTH,
        };
        Some((pill, self.until))
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use ledge_core::login_code;

    use super::*;

    fn pill(now: Instant) -> CodePill {
        let notice = Notice {
            id: ToastId(1),
            app_name: "Mail".to_owned(),
            app: None,
            title: String::new(),
            body: String::new(),
            time: SystemTime::UNIX_EPOCH,
            code: login_code::extract("Your login code is 482913"),
        };
        CodePill::new(notice, now)
    }

    fn title(pill: &CodePill, now: Instant) -> Option<String> {
        pill.pill(now).map(|(shown, _)| shown.title)
    }

    #[test]
    fn a_code_leaves_after_its_time() {
        let now = Instant::now();
        let pill = pill(now);
        assert_eq!(title(&pill, now).as_deref(), Some("Copy 482913"));
        assert_eq!(title(&pill, now + LIFETIME), None);
    }

    #[test]
    fn a_copied_code_is_hidden_and_leaves_soon() {
        let now = Instant::now();
        let mut pill = pill(now);
        pill.mark_copied(ToastId(2), now);
        assert_eq!(title(&pill, now).as_deref(), Some("Copy 482913"));
        pill.mark_copied(ToastId(1), now);
        assert_eq!(title(&pill, now).as_deref(), Some("Copied"));
        assert_eq!(title(&pill, now + AFTER_COPY), None);
    }
}
