//! The right-click menu of the desktop and of folders, drawn by Ledge with every entry of Windows.
//!
//! A small DLL in Explorer reports the request; everything else happens in this process. When
//! anything fails, Explorer shows its own menu. See `docs/EXPLORER.md`.

mod aim;
mod label;
mod level;
mod open_menu;
mod paint;
mod placement;
mod rows;
mod safety;
mod worker;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::{
    Result, ease_of_access,
    explorer::{
        self, FolderHook, FolderMenuRequest, MenuHost, MenuTrigger, is_folder_window,
        shell_process, show_original,
    },
    monitors::{self, Monitor, MonitorRole},
    process::ProcessId,
    shell::Waker,
    surface::{Input, SurfaceId},
    windows_list::{self, WindowChange, WindowWatcher},
};

use super::listening::Listening;
use crate::{preferences::Preferences, worker::Worker};
pub use level::Stage;
use open_menu::{Next, OpenMenu};
use safety::{CrashWatch, Verdict};

/// What the callbacks of Windows leave for the next turn of the message loop.
#[derive(Default)]
struct Inbox {
    request: Cell<Option<FolderMenuRequest>>,
    has_new_folder: Cell<bool>,
}

pub struct ContextMenu {
    waker: Waker,
    preferences: Rc<Preferences>,
    inbox: Rc<Inbox>,
    connection: RefCell<Listening<Connection>>,
    crashes: RefCell<CrashWatch>,
    /// Explorer ended too often: the switch is about to be turned off.
    has_given_up: Cell<bool>,
    open: RefCell<Option<OpenMenu>>,
}

/// The link with one Explorer process.
struct Connection {
    // Declared first: the hook goes away before the window that answers it.
    hook: FolderHook,
    _host: MenuHost,
    _watcher: WindowWatcher,
    explorer: ProcessId,
}

impl ContextMenu {
    pub fn new(waker: Waker, preferences: Rc<Preferences>) -> Self {
        Self {
            waker,
            preferences,
            inbox: Rc::default(),
            connection: RefCell::default(),
            crashes: RefCell::default(),
            has_given_up: Cell::default(),
            open: RefCell::default(),
        }
    }

    /// Loads or removes the hook when the switch has moved or when Explorer has restarted.
    pub fn follow(&self, switch: Switch) {
        let explorer = shell_process();
        self.notice_restart(explorer);
        if switch == Switch::Off {
            self.has_given_up.set(false);
            self.crashes.take();
            self.connection.take();
            self.close();
            return;
        }
        let Some(explorer) = explorer.filter(|_| !self.has_given_up.get()) else {
            return;
        };
        self.connection.borrow_mut().follow(switch, || {
            self.crashes.borrow_mut().used(Instant::now());
            Connection::open(explorer, self.waker, &self.inbox)
        });
    }

    /// Takes what the callbacks left.
    pub fn poll(&self) {
        if self.has_given_up.get() {
            eprintln!("ledge: Explorer ended twice, the right-click menu is now off");
            self.preferences
                .change(|settings| settings.set_feature(Feature::ContextMenu, Switch::Off));
        }
        if self.inbox.has_new_folder.take()
            && let Some(connection) = self.connection.borrow_mut().connected_mut()
            && let Err(error) = connection.hook.follow_folders()
        {
            eprintln!("ledge: a folder keeps the menu of Windows: {error}");
        }
        if let Some(request) = self.inbox.request.take() {
            self.crashes.borrow_mut().used(Instant::now());
            match self.start(request) {
                Ok(menu) => {
                    self.open.replace(Some(menu));
                }
                Err(error) => {
                    eprintln!("ledge: cannot start the right-click menu: {error}");
                    give_back(request);
                }
            }
        }
    }

    /// Returns false when the surface is not one of the menu.
    pub fn handle(&self, surface: SurfaceId, input: Input) -> bool {
        let mut open = self.open.borrow_mut();
        let Some(next) = open.as_mut().and_then(|menu| menu.handle(surface, input)) else {
            return false;
        };
        finish(&mut open, next);
        true
    }

    /// Returns true while another frame is needed.
    pub fn animate(&self, stage: &Stage<'_>) -> bool {
        let mut open = self.open.borrow_mut();
        let Some(menu) = open.as_mut() else {
            return false;
        };
        let (next, is_moving) = menu.animate(stage).unwrap_or_else(|error| {
            eprintln!("ledge: cannot show the right-click menu: {error}");
            (Next::Original, false)
        });
        finish(&mut open, next);
        is_moving
    }

    pub fn is_open(&self) -> bool {
        self.open.borrow().is_some()
    }

    pub fn close(&self) {
        self.open.take();
    }

    fn notice_restart(&self, explorer: Option<ProcessId>) {
        let previous = self
            .connection
            .borrow()
            .connected()
            .map(|connection| connection.explorer);
        if previous.is_none() || previous == explorer {
            return;
        }
        self.connection.take();
        self.close();
        let verdict = self.crashes.borrow_mut().explorer_ended(Instant::now());
        if verdict == Verdict::GiveUp {
            self.has_given_up.set(true);
            // The settings are being read: they change on the next turn of the loop.
            self.waker.wake();
        }
    }

    fn start(&self, request: FolderMenuRequest) -> anyhow::Result<OpenMenu> {
        let mut monitor = monitor_of(request)?;
        // A long menu scrolls, so it bears any size of text.
        monitor.scale *= ease_of_access::read()?.text_scale.0;
        let worker = Worker::start("menu", self.waker, move |inbox, reporter| {
            worker::run(request, inbox, reporter);
        });
        worker.begin()?;
        Ok(OpenMenu::new(request, worker, monitor))
    }
}

impl Connection {
    fn open(explorer: ProcessId, waker: Waker, inbox: &Rc<Inbox>) -> Result<Self> {
        let requests = Rc::clone(inbox);
        let host = MenuHost::open(move |request| {
            requests.request.set(Some(request));
            waker.wake();
        })?;
        let folders = Rc::clone(inbox);
        let watcher = windows_list::watch(move |change| {
            let (WindowChange::Appeared(window)
            | WindowChange::Focused(window)
            | WindowChange::Renamed(window)) = change
            else {
                return;
            };
            if is_folder_window(window) && !folders.has_new_folder.replace(true) {
                waker.wake();
            }
        })?;
        let mut hook = FolderHook::load()?;
        hook.follow_folders()?;
        Ok(Self {
            hook,
            _host: host,
            _watcher: watcher,
            explorer,
        })
    }
}

fn finish(open: &mut Option<OpenMenu>, next: Next) {
    if next == Next::Stay {
        return;
    }
    // The menu of Ledge leaves the screen before the one of Windows comes.
    let request = open.take().map(|menu| menu.request());
    if next == Next::Original
        && let Some(request) = request
    {
        give_back(request);
    }
}

fn give_back(request: FolderMenuRequest) {
    if let Err(error) = show_original(request) {
        eprintln!("ledge: Explorer cannot show its menu: {error}");
    }
}

/// The screen where the menu opens.
fn monitor_of(request: FolderMenuRequest) -> anyhow::Result<Monitor> {
    let (x, y) = match request.trigger {
        MenuTrigger::Pointer { x, y } => (x, y),
        MenuTrigger::Keyboard => explorer::view_corner(request),
    };
    let mut screens = monitors::list()?;
    let index = screens
        .iter()
        .position(|screen| {
            let bounds = screen.bounds;
            let right = bounds.x.saturating_add_unsigned(bounds.width);
            let bottom = bounds.y.saturating_add_unsigned(bounds.height);
            (bounds.x..right).contains(&x) && (bounds.y..bottom).contains(&y)
        })
        .or_else(|| {
            screens
                .iter()
                .position(|screen| screen.role == MonitorRole::Primary)
        });
    index
        .map(|index| screens.swap_remove(index))
        .ok_or_else(|| anyhow::anyhow!("there is no screen"))
}
