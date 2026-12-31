//! The virtual desktops of Windows, for the pill that shows them.

use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{self, Receiver},
};

use ledge_core::{
    switch::Switch,
    text::{CharLimit, sanitize},
};
use ledge_win::{
    Result,
    shell::Waker,
    virtual_desktops::{self, DesktopWatcher, VirtualDesktop, VirtualDesktops},
};

use crate::bar::{DesktopAction, DesktopDot, DesktopsPill};

const NAME_LIMIT: CharLimit = CharLimit(40);

enum Watch {
    Off,
    On {
        reports: Receiver<VirtualDesktops>,
        _watcher: DesktopWatcher,
    },
    /// Not tried again until the user turns the pill off and on.
    Failed,
}

pub struct Desktops {
    waker: Waker,
    watch: RefCell<Watch>,
    pill: RefCell<Option<DesktopsPill>>,
    /// What the wheel turned since the last change of desktop.
    turned: Cell<f32>,
}

impl Desktops {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            watch: RefCell::new(Watch::Off),
            pill: RefCell::default(),
            turned: Cell::default(),
        }
    }

    /// Applies the switch of the settings.
    pub fn follow(&self, switch: Switch) {
        let mut watch = self.watch.borrow_mut();
        match (&*watch, switch) {
            (Watch::Off, Switch::On) => *watch = start(self.waker),
            (Watch::On { .. } | Watch::Failed, Switch::Off) => {
                *watch = Watch::Off;
                self.pill.replace(None);
            }
            _ => {}
        }
    }

    pub fn poll(&self) {
        if let Watch::On { reports, .. } = &*self.watch.borrow()
            && let Some(latest) = reports.try_iter().last()
        {
            self.pill.replace(pill_of(latest));
        }
    }

    /// `None` with a single desktop.
    pub fn pill(&self) -> Option<DesktopsPill> {
        self.pill.borrow().clone()
    }

    pub fn run(&self, action: DesktopAction) -> Result<()> {
        match action {
            DesktopAction::GoTo(id) => virtual_desktops::go_to(id),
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
    use ledge_win::virtual_desktops::DesktopId;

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
