//! Moves and resizes a window from any of its points, with the Windows key and the mouse.

use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use ledge_core::{
    geometry::Rect,
    window_rules::{Corner, moved, nearest_corner, resized},
};
use ledge_win::{
    pointer_hook::{GripButton, GripEvent, PointerHook, keep_start_closed},
    process::Elevation,
    shell::Waker,
    surface::{pointer_position, wait_for_frame},
    windows_list::{self, Sizing, Slide, WindowChange, WindowId, WindowState},
};

use crate::features::placement::{to_bounds, to_rect};

const RENEWAL: Duration = Duration::from_secs(30);

/// Takes the clicks made with the Windows key until it is dropped.
pub struct Drags {
    hook: PointerHook,
    changes: Receiver<WindowChange>,
    renewed: Cell<Instant>,
}

impl Drags {
    pub fn start(waker: Waker) -> ledge_win::Result<Self> {
        let (events, clicks) = mpsc::channel();
        let (reports, changes) = mpsc::channel();
        let hook = PointerHook::install(move |event| {
            // The hook goes before the thread that follows the pointer.
            let _is_heard = events.send(event);
        })?;
        let reporter = Reporter { reports, waker };
        // It ends with the hook, which holds the other end of the channel.
        thread::Builder::new()
            .name("ledge window drag".to_owned())
            .spawn(move || serve(&clicks, &reporter))?;
        Ok(Self {
            hook,
            changes,
            renewed: Cell::new(Instant::now()),
        })
    }

    /// The drags that started and ended, as Windows would tell them.
    pub fn changes(&self) -> impl Iterator<Item = WindowChange> + '_ {
        self.changes.try_iter()
    }

    /// Windows may have removed the hook without a word.
    pub fn keep_alive(&self) {
        if self.renewed.get().elapsed() >= RENEWAL {
            self.renewed.set(Instant::now());
            self.hook.renew();
        }
    }
}

struct Reporter {
    reports: Sender<WindowChange>,
    waker: Waker,
}

impl Reporter {
    fn tell(&self, change: WindowChange) {
        // Nobody listens any more when the user has just turned this off.
        let _is_heard = self.reports.send(change);
        self.waker.wake();
    }
}

fn serve(clicks: &Receiver<GripEvent>, reporter: &Reporter) {
    while let Ok(click) = clicks.recv() {
        let GripEvent::Taken(button) = click else {
            continue;
        };
        keep_start_closed();
        if let Some(grip) = Grip::take(button) {
            reporter.tell(WindowChange::MoveStarted(grip.window));
            grip.follow(clicks);
            reporter.tell(WindowChange::Moved(grip.window));
        }
    }
}

/// A window in the hand of the user.
struct Grip {
    window: WindowId,
    slide: Slide,
    pointer: (i32, i32),
    before: Rect,
    /// The corner that follows the pointer, and the least size. `None` to move the whole window.
    pull: Option<(Corner, (i32, i32))>,
}

impl Grip {
    /// `None` when there is no window there that Ledge may move.
    fn take(button: GripButton) -> Option<Self> {
        let pointer = pointer_position().ok()?;
        let found = windows_list::at(pointer)?;
        let (window, is_fixed) = (found.id, windows_list::sizing(found.id) == Sizing::Fixed);
        if found.state != WindowState::Normal
            || found.elevation == Elevation::Elevated
            || (button == GripButton::Right && is_fixed)
        {
            return None;
        }
        if let Err(error) = windows_list::focus(window) {
            eprintln!("ledge: cannot bring the window in hand to the front: {error}");
        }
        let before = to_rect(windows_list::visible_bounds(window).ok()?);
        let least = || windows_list::least_size(window).unwrap_or_default();
        Some(Self {
            window,
            slide: Slide::new(window).ok()?,
            pointer,
            before,
            pull: (button == GripButton::Right).then(|| (nearest_corner(before, pointer), least())),
        })
    }

    /// Returns once the button is up.
    fn follow(&self, clicks: &Receiver<GripEvent>) {
        let mut last = self.pointer;
        loop {
            // Read first: the last place of the pointer counts too.
            let is_held = matches!(clicks.try_recv(), Err(TryRecvError::Empty));
            if let Ok(pointer) = pointer_position()
                && pointer != last
            {
                last = pointer;
                if self.bring(pointer).is_err() {
                    // The window closed, or no longer answers.
                    return;
                }
            }
            if !is_held {
                return;
            }
            wait_for_frame();
        }
    }

    fn bring(&self, pointer: (i32, i32)) -> ledge_win::Result<()> {
        let by = (pointer.0 - self.pointer.0, pointer.1 - self.pointer.1);
        match self.pull {
            None => {
                let place = moved(self.before, by);
                self.slide.move_to(place.x, place.y)
            }
            Some((corner, least)) => {
                let place = resized(self.before, corner, by, least);
                self.slide.resize_to(to_bounds(place)).map(drop)
            }
        }
    }
}
