//! Opens a set of windows: moves those that are open, starts the others one after the other.

use std::{cell::RefCell, sync::mpsc::Receiver};

use ledge_core::spaces::SavedWindow;
use ledge_win::shell::Waker;

use super::scene::Scene;
use crate::worker::{Reporter, Wake, Worker, wait};

/// Windows to open together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// What the user calls them.
    pub name: String,
    pub windows: Vec<SavedWindow>,
}

/// How far the opening is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Step {
        name: String,
        /// What is being opened now.
        window: String,
        done: usize,
        total: usize,
    },
    Finished {
        name: String,
        /// One sentence for each window that is not in its place.
        problems: Vec<String>,
    },
}

impl Progress {
    /// What to tell the user.
    pub fn sentence(&self) -> String {
        match self {
            Self::Step {
                name,
                window,
                done,
                total,
            } => format!("{name}: opening {window}, {} of {total}", done + 1),
            Self::Finished { name, problems } if problems.is_empty() => format!("{name} is open"),
            Self::Finished { name, problems } => {
                format!("{name} is open, but {}", problems.join(", "))
            }
        }
    }
}

pub struct Opener {
    worker: Worker<Opening, Progress>,
    progress: RefCell<Option<Progress>>,
}

impl Opener {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("window opener", waker, run),
            progress: RefCell::default(),
        }
    }

    pub fn poll(&self) {
        if let Some(latest) = self.worker.updates().last() {
            self.progress.replace(Some(latest));
        }
    }

    pub fn progress(&self) -> Option<Progress> {
        self.progress.borrow().clone()
    }

    /// A new opening replaces the one in progress after its current window.
    pub fn open(&self, opening: Opening) {
        if !self.worker.send(opening) {
            eprintln!("ledge: the thread that opens windows has stopped");
        }
    }
}

fn run(requests: &Receiver<Opening>, reporter: &Reporter<Progress>) {
    let mut newer = None;
    loop {
        let opening = match newer.take() {
            Some(opening) => opening,
            None => match wait(requests, None) {
                Wake::Request(opening) => opening,
                _ => return,
            },
        };
        newer = Scene::read().open(&opening, requests, reporter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_is_told_what_happens() {
        let step = Progress::Step {
            name: "Work".to_owned(),
            window: "Editor".to_owned(),
            done: 1,
            total: 3,
        };
        assert_eq!(step.sentence(), "Work: opening Editor, 2 of 3");
        let finished = |problems: &[&str]| Progress::Finished {
            name: "Work".to_owned(),
            problems: problems.iter().map(|&text| text.to_owned()).collect(),
        };
        assert_eq!(finished(&[]).sentence(), "Work is open");
        let sentence = finished(&["Editor opened no window"]).sentence();
        assert_eq!(sentence, "Work is open, but Editor opened no window");
    }
}
