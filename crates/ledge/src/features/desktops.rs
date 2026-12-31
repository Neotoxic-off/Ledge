//! The virtual desktops of Windows, for the pill that shows them.

use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{self, Receiver},
};

use ledge_core::{
    switch::Switch,
    text::{CharLimit, sanitize},
    window_rules::DesktopNumber,
};
use ledge_win::{
    Result,
    shell::Waker,
    virtual_desktops::{self, DesktopId, DesktopWatcher, VirtualDesktop, VirtualDesktops},
};

use crate::bar::{DesktopAction, DesktopDot, DesktopsPill};

const NAME_LIMIT: CharLimit = CharLimit(40);

/// What the keyboard asks of the desktops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopCommand {
    GoTo(DesktopNumber),
    /// The one before the current one.
    Last,
    /// This many to the right, or to the left when negative.
    Step(i32),
}

enum Watch {
    Off,
    On {
        reports: Receiver<VirtualDesktops>,
        _watcher: DesktopWatcher,
    },
    /// Not tried again until the user turns the pill off or on.
    Failed,
}

pub struct Desktops {
    waker: Waker,
    watch: RefCell<Watch>,
    is_shown: Cell<Switch>,
    pill: RefCell<Option<DesktopsPill>>,
    visits: Cell<Visits>,
    /// What the wheel turned since the last change of desktop.
    turned: Cell<f32>,
}

impl Desktops {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            watch: RefCell::new(Watch::Off),
            is_shown: Cell::default(),
            pill: RefCell::default(),
            visits: Cell::default(),
            turned: Cell::default(),
        }
    }

    /// Applies the switch of the pill. The desktops are followed without it too: a key goes back to the last one.
    pub fn follow(&self, switch: Switch) {
        let has_changed = self.is_shown.replace(switch) != switch;
        let mut watch = self.watch.borrow_mut();
        let is_waiting = match &*watch {
            Watch::Off => true,
            Watch::On { .. } => false,
            Watch::Failed => has_changed,
        };
        if is_waiting {
            *watch = start(self.waker);
        }
    }

    pub fn poll(&self) {
        let watch = self.watch.borrow();
        let Watch::On { reports, .. } = &*watch else {
            return;
        };
        for latest in reports.try_iter() {
            let current = latest.current.and_then(|index| latest.all.get(index));
            let visits = self.visits.get();
            self.visits.set(visits.after(current.map(|one| one.id)));
            self.pill.replace(pill_of(latest));
        }
    }

    /// `None` with a single desktop, or while the pill is off.
    pub fn pill(&self) -> Option<DesktopsPill> {
        let is_shown = self.is_shown.get().is_on();
        self.pill.borrow().clone().filter(|_| is_shown)
    }

    /// Does nothing when the desktop does not exist.
    pub fn obey(&self, command: DesktopCommand) -> Result<()> {
        let target = match command {
            DesktopCommand::GoTo(number) => virtual_desktops::numbered(number.get())?,
            DesktopCommand::Last => self.visits.get().last,
            DesktopCommand::Step(steps) => return virtual_desktops::step(steps),
        };
        target.map_or(Ok(()), virtual_desktops::go_to)
    }

    pub fn run(&self, action: DesktopAction) -> Result<()> {
        match action {
            // The user is there already: every desktop then, to choose another one.
            DesktopAction::GoTo(id) if self.visits.get().current == Some(id) => {
                virtual_desktops::open_task_view()
            }
            DesktopAction::GoTo(id) => virtual_desktops::go_to(id),
            DesktopAction::CloseCurrent => virtual_desktops::close_current(),
            DesktopAction::Turn(steps) => {
                let (step, rest) = turn(self.turned.get(), steps);
                self.turned.set(rest);
                step.map_or(Ok(()), virtual_desktops::step)
            }
            DesktopAction::Add => virtual_desktops::add(),
            DesktopAction::OpenTaskView => virtual_desktops::open_task_view(),
        }
    }
}

/// Where the user is, and where they were before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Visits {
    current: Option<DesktopId>,
    last: Option<DesktopId>,
}

impl Visits {
    fn after(self, now: Option<DesktopId>) -> Self {
        if now.is_none() || now == self.current {
            return self;
        }
        Self {
            current: now,
            last: self.current,
        }
    }
}

fn start(waker: Waker) -> Watch {
    let (sender, reports) = mpsc::channel();
    let watcher = virtual_desktops::watch(move |desktops| {
        // Nobody listens any more when the pill has just been turned off.
        let _receiver_left = sender.send(desktops);
        waker.wake();
    });
    match watcher {
        Ok(watcher) => Watch::On {
            reports,
            _watcher: watcher,
        },
        Err(error) => {
            eprintln!("ledge: cannot follow the desktops: {error}");
            Watch::Failed
        }
    }
}

/// The desktop to go to, once the wheel has turned by a whole step, and what is left for the next
/// one. A touchpad sends small parts of a step.
fn turn(turned: f32, steps: f32) -> (Option<i32>, f32) {
    let total = turned + steps;
    if total >= 1.0 {
        (Some(-1), 0.0)
    } else if total <= -1.0 {
        (Some(1), 0.0)
    } else {
        (None, total)
    }
}

fn pill_of(desktops: VirtualDesktops) -> Option<DesktopsPill> {
    if desktops.all.len() < 2 {
        return None;
    }
    let named = desktops.all.into_iter().zip(1..);
    Some(DesktopsPill {
        dots: named
            .map(|(desktop, number)| dot(desktop, number))
            .collect(),
        current: desktops.current,
    })
}

fn dot(desktop: VirtualDesktop, number: usize) -> DesktopDot {
    let chosen = desktop.name.map(|name| sanitize(&name, NAME_LIMIT));
    DesktopDot {
        id: desktop.id,
        name: chosen
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("Desktop {number}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktops(names: &[Option<&str>]) -> VirtualDesktops {
        let all = names.iter().map(|name| VirtualDesktop {
            id: DesktopId::from_bytes([1; 16]),
            name: name.map(str::to_owned),
        });
        VirtualDesktops {
            all: all.collect(),
            current: Some(0),
        }
    }

    #[test]
    fn the_last_desktop_is_the_one_before() {
        let [one, two] = [1, 2].map(|byte| DesktopId::from_bytes([byte; 16]));
        let visits = Visits::default().after(Some(one)).after(Some(one));
        assert_eq!(visits.last, None);
        let there = visits.after(None).after(Some(two)).after(Some(two));
        assert_eq!(there.last, Some(one));
        assert_eq!(there.after(Some(one)).last, Some(two));
    }

    #[test]
    fn a_single_desktop_has_no_pill() {
        assert_eq!(pill_of(desktops(&[Some("Work")])), None);
    }

    #[test]
    fn a_desktop_has_the_name_of_the_user_or_its_number() {
        let pill = pill_of(desktops(&[None, Some("Work"), Some(" ")]));
        let dots = pill.map(|pill| pill.dots).unwrap_or_default();
        let names: Vec<&str> = dots.iter().map(|dot| dot.name.as_str()).collect();
        assert_eq!(names, ["Desktop 1", "Work", "Desktop 3"]);
    }

    #[test]
    fn the_wheel_changes_desktop_at_each_whole_step() {
        assert_eq!(turn(0.0, 1.0), (Some(-1), 0.0));
        assert_eq!(turn(0.0, -3.0), (Some(1), 0.0));
        assert_eq!(turn(0.5, 0.25), (None, 0.75));
        assert_eq!(turn(0.75, 0.25), (Some(-1), 0.0));
    }
}
