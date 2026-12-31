//! A menu on the screen with its submenus, and how the user moves through them.

mod keys;
mod pointer;

use std::time::{Duration, Instant};

use ledge_win::{
    Result,
    explorer::{self, Choice, FolderMenuRequest, MenuTrigger, SubmenuId, Target},
    monitors::Monitor,
    surface::{Button, Input, SurfaceId},
};

use super::{
    aim::Pixel,
    level::{Level, Means, Stage},
    placement::Anchor,
    rows::{
        Act, Row, Submenu, Verb, arrange, choice_for, first_rows, layout_rows, sort_rows,
        submenu_rows,
    },
    worker::{Request, Update},
};
use crate::worker::Worker;

/// Windows gets this long to give its entries before the first rows are shown without them.
const PATIENCE: Duration = Duration::from_millis(100);
/// Without even the folder after this, Explorer shows its own menu.
const GIVE_UP: Duration = Duration::from_secs(1);
const SUBMENU_DELAY: Duration = Duration::from_millis(200);

/// Whether the menu goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    Close,
    /// Close, and let Explorer show its own menu.
    Original,
}

/// A row whose submenu opens, or whose neighbours' submenu closes, at a given time.
#[derive(Debug, Clone, Copy)]
struct Pending {
    level: usize,
    row: usize,
    due: Instant,
    means: Means,
}

pub struct OpenMenu {
    request: FolderMenuRequest,
    worker: Worker<Request, Update>,
    monitor: Monitor,
    asked: Instant,
    target: Option<Target>,
    /// The first menu, then each open submenu.
    levels: Vec<Level>,
    /// The menu that the keyboard moves in.
    active: usize,
    pointer: Option<Pixel>,
    pending: Option<Pending>,
    /// A submenu that Windows is filling.
    awaited: Option<(SubmenuId, Pending)>,
    /// Chosen before Windows gave its entries.
    early: Option<Verb>,
}

impl OpenMenu {
    pub fn new(
        request: FolderMenuRequest,
        worker: Worker<Request, Update>,
        monitor: Monitor,
    ) -> Self {
        Self {
            request,
            worker,
            monitor,
            asked: Instant::now(),
            target: None,
            levels: Vec::new(),
            active: 0,
            pointer: None,
            pending: None,
            awaited: None,
            early: None,
        }
    }

    pub const fn request(&self) -> FolderMenuRequest {
        self.request
    }

    /// Returns `None` when the surface is not one of this menu.
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> Option<Next> {
        let level = self.levels.iter().position(|shown| shown.id() == surface)?;
        let next = match input {
            Input::Move { x, y } => {
                self.move_pointer(level, x, y);
                Next::Stay
            }
            Input::Leave => {
                self.leave(level);
                Next::Stay
            }
            Input::Release {
                x,
                y,
                button: Button::Left | Button::Right,
            } => self.levels[level]
                .row_at(x, y)
                .map_or(Next::Stay, |row| self.choose(level, row, Means::Pointer)),
            Input::Wheel { steps, .. } => {
                self.levels[level].turn_wheel(steps);
                Next::Stay
            }
            Input::Key(press) => self.press_key(press),
            Input::Assist(assist) => self.assist(level, assist),
            Input::FocusLost if level == 0 => Next::Close,
            _ => Next::Stay,
        };
        Some(next)
    }

    /// Takes what the worker found and moves the menus. The second value is true while another
    /// frame is needed.
    pub fn animate(&mut self, stage: &Stage<'_>) -> Result<(Next, bool)> {
        let updates: Vec<Update> = self.worker.updates().collect();
        for update in updates {
            let next = self.take(stage, update)?;
            if next != Next::Stay {
                return Ok((next, false));
            }
        }
        let next = self.wait_for_windows(stage)?;
        if next != Next::Stay {
            return Ok((next, false));
        }
        self.settle(stage)?;
        let mut is_moving = self.pending.is_some() || self.is_waiting();
        for level in &mut self.levels {
            is_moving |= level.animate(stage)?;
        }
        Ok((Next::Stay, is_moving))
    }

    /// True until the first rows are on the screen.
    fn is_waiting(&self) -> bool {
        self.levels.is_empty() && self.early.is_none()
    }

    fn take(&mut self, stage: &Stage<'_>, update: Update) -> Result<Next> {
        match update {
            Update::Target(target) => self.target = Some(target),
            Update::Failed => return Ok(Next::Original),
            Update::Loaded(items) => {
                if let Some(verb) = self.early {
                    if let Some(choice) = choice_for(verb, &items) {
                        self.run(choice);
                    }
                    return Ok(Next::Close);
                }
                let target = self.target.unwrap_or(Target::Files);
                let rows = arrange(target, items, explorer::can_paste());
                return self.show_first(stage, rows);
            }
            Update::Submenu(submenu, items) => {
                if let Some((_, origin)) = self.awaited.take_if(|(awaited, _)| *awaited == submenu)
                {
                    self.open_submenu(stage, origin, submenu_rows(items))?;
                }
            }
        }
        Ok(Next::Stay)
    }

    /// Shows the rows that Ledge knows when Windows is slow.
    fn wait_for_windows(&mut self, stage: &Stage<'_>) -> Result<Next> {
        if !self.is_waiting() {
            return Ok(Next::Stay);
        }
        match self.target {
            Some(target) if self.asked.elapsed() > PATIENCE => {
                self.show_first(stage, first_rows(target, explorer::can_paste()))
            }
            None if self.asked.elapsed() > GIVE_UP => Ok(Next::Original),
            _ => Ok(Next::Stay),
        }
    }

    fn show_first(&mut self, stage: &Stage<'_>, rows: Vec<Row>) -> Result<Next> {
        if let Some(first) = self.levels.first_mut() {
            first.replace(stage, rows)?;
            return Ok(Next::Stay);
        }
        let mut first = Level::open(stage, &self.monitor, self.anchor(), rows)?;
        // Without the keyboard, a click elsewhere would not close the menu.
        if !first.take_focus() {
            return Ok(Next::Original);
        }
        if self.request.trigger == MenuTrigger::Keyboard {
            first.step(true);
        }
        self.levels.push(first);
        Ok(Next::Stay)
    }

    // shortcut: the keyboard opens the menu at the corner of the screen part that shows the
    // folder, use the place of the focused file when its size is known.
    fn anchor(&self) -> Anchor {
        match self.request.trigger {
            MenuTrigger::Pointer { x, y } => Anchor::Point { x, y },
            MenuTrigger::Keyboard => {
                let corner = explorer::view_corner(self.request);
                Anchor::Point {
                    x: corner.0,
                    y: corner.1,
                }
            }
        }
    }

    fn choose(&mut self, level: usize, row: usize, means: Means) -> Next {
        match self.levels[level].act(row) {
            Some(Act::Choose(choice)) => {
                self.run(choice);
                Next::Close
            }
            Some(Act::ChooseLater(verb)) => {
                // The menu disappears now; the command runs when Windows has given it.
                self.early = Some(verb);
                self.levels.clear();
                self.pending = None;
                Next::Stay
            }
            Some(Act::Open(_)) => {
                self.pending = Some(Pending {
                    level,
                    row,
                    due: Instant::now(),
                    means,
                });
                Next::Stay
            }
            Some(Act::ShowOriginal) => Next::Original,
            Some(Act::Wait) | None => Next::Stay,
        }
    }

    fn run(&self, choice: Choice) {
        if !self.worker.send(Request::Run(choice)) {
            eprintln!("ledge: the thread of the menu has stopped");
        }
    }

    /// Opens and closes submenus once the pointer has stayed long enough on a row.
    fn settle(&mut self, stage: &Stage<'_>) -> Result<()> {
        let now = Instant::now();
        let Some(pending) = self.pending.take_if(|pending| pending.due <= now) else {
            return Ok(());
        };
        let is_already_open = self
            .levels
            .get(pending.level + 1)
            .is_some_and(|submenu| submenu.opener == Some(pending.row));
        if is_already_open {
            return Ok(());
        }
        self.levels.truncate(pending.level + 1);
        self.active = self.active.min(pending.level);
        self.awaited = None;
        let Some(level) = self.levels.get_mut(pending.level) else {
            return Ok(());
        };
        level.select(Some(pending.row), pending.means);
        match level.act(pending.row) {
            Some(Act::Open(Submenu::Layouts)) => self.open_submenu(stage, pending, layout_rows()),
            Some(Act::Open(Submenu::SortKeys)) => self.open_submenu(stage, pending, sort_rows()),
            Some(Act::Open(Submenu::Windows(submenu))) => {
                self.awaited = Some((submenu, pending));
                self.worker.send(Request::OpenSubmenu(submenu));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn open_submenu(&mut self, stage: &Stage<'_>, origin: Pending, rows: Vec<Row>) -> Result<()> {
        let anchor = self
            .levels
            .get(origin.level)
            .and_then(|parent| parent.anchor_of(origin.row));
        let (Some(anchor), false) = (anchor, rows.is_empty()) else {
            return Ok(());
        };
        let mut submenu = Level::open(stage, &self.monitor, anchor, rows)?;
        submenu.opener = Some(origin.row);
        if origin.means == Means::Keyboard {
            submenu.step(true);
            self.active = origin.level + 1;
        }
        self.levels.truncate(origin.level + 1);
        self.levels.push(submenu);
        Ok(())
    }
}
