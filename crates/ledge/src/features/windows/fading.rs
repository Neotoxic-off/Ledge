//! Makes windows see-through, on a thread of its own: a program that is slow to answer must not hold
//! the interface back.

use std::{cell::Cell, path::Path, sync::mpsc::Receiver};

use ledge_core::{settings::Settings, window_rules::WindowOpacity};
use ledge_win::{
    process::Elevation,
    shell::Waker,
    windows_list::{self, LoanKind, Loans, WindowId, WindowInfo},
};

use super::rules::effects_of;
use crate::worker::Worker;

enum Request {
    /// The opacity of each window of the desktop. The others keep theirs.
    Show(Vec<(WindowId, WindowOpacity)>),
    /// Every window as its program made it.
    Clear,
}

pub struct Fading {
    worker: Worker<Request, ()>,
    is_used: Cell<bool>,
}

impl Fading {
    pub fn start(folder: &Path, waker: Waker) -> Self {
        let folder = folder.to_owned();
        let run = move |requests: &Receiver<Request>, _: &_| {
            serve(requests, Loans::open(&folder, LoanKind::Faded));
        };
        Self {
            worker: Worker::start("window opacity", waker, run).writing(),
            is_used: Cell::default(),
        }
    }

    pub fn follow(&self, windows: &[WindowInfo], active: Option<WindowId>, settings: &Settings) {
        let wanted: Vec<_> = windows
            .iter()
            .filter(|window| window.elevation == Elevation::Standard)
            .map(|window| (window.id, opacity_of(window, active, settings)))
            .collect();
        let is_plain = wanted
            .iter()
            .all(|(_, opacity)| *opacity == WindowOpacity::MAX);
        if is_plain && !self.is_used.get() {
            return;
        }
        self.is_used.set(true);
        self.worker.request(Request::Show(wanted));
    }

    pub fn clear(&self) {
        if self.is_used.take() {
            self.worker.request(Request::Clear);
        }
    }
}

/// A rule wins over what is asked of every window that is not in use.
fn opacity_of(window: &WindowInfo, active: Option<WindowId>, settings: &Settings) -> WindowOpacity {
    let of_rule = effects_of(window, settings).opacity;
    of_rule.unwrap_or(if active == Some(window.id) {
        WindowOpacity::MAX
    } else {
        settings.inactive_opacity
    })
}

fn serve(requests: &Receiver<Request>, mut loans: Loans) {
    let mut refused = Vec::new();
    while let Ok(first) = requests.recv() {
        // Only the newest state counts.
        match requests.try_iter().last().unwrap_or(first) {
            Request::Clear => {
                let borrowed: Vec<WindowId> = loans.windows().collect();
                for window in borrowed {
                    give_back(&mut loans, window);
                }
                refused.clear();
            }
            Request::Show(wanted) => {
                loans.forget_closed();
                for (window, opacity) in wanted {
                    if opacity == WindowOpacity::MAX {
                        give_back(&mut loans, window);
                    } else if !refused.contains(&window)
                        && let Err(error) = fade(&mut loans, window, opacity)
                    {
                        eprintln!("ledge: a window keeps its opacity: {error}");
                        refused.push(window);
                    }
                }
            }
        }
    }
}

fn fade(loans: &mut Loans, window: WindowId, opacity: WindowOpacity) -> ledge_win::Result<()> {
    loans.take(window)?;
    windows_list::set_opacity(window, opacity.get())
}

fn give_back(loans: &mut Loans, window: WindowId) {
    if let Err(error) = loans.end(window) {
        eprintln!("ledge: cannot make a window opaque again: {error}");
    }
}
