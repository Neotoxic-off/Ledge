//! Spaces: sets of windows that open together.

mod apps_page;
mod edit_page;
mod row;
mod view;

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::Receiver,
};

use ledge_core::{
    spaces::{
        SavedWindow, Space, SpaceNotifications, SpaceNumber, Target, add_window, first_free_number,
        ready_made,
    },
    store::{load_or_back_up, save_json},
    text::{CharLimit, sanitize},
};
use ledge_win::shell::Waker;

use super::placement::{Catalogue, Opener, Opening, capture, displays};
use crate::worker::{Reporter, Wake, Worker, wait};
pub use view::SpacesView;

const FILE: &str = "spaces.json";
const NAME_LIMIT: CharLimit = CharLimit(40);

/// Which space receives the windows of the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiving {
    NewSpace,
    /// The position of the space.
    Space(usize),
}

enum Request {
    Save(Vec<Space>),
    ReadCatalogue,
    Capture(Receiving),
}

enum Update {
    Catalogue(Catalogue),
    Captured(Receiving, Vec<SavedWindow>),
}

pub struct Spaces {
    opener: Rc<Opener>,
    worker: Worker<Request, Update>,
    list: RefCell<Vec<Space>>,
    /// The space opened last. Its choice about notifications counts.
    current: Cell<Option<usize>>,
    /// `None` once the answer came, or no longer matters.
    awaited: Cell<Option<Receiving>>,
    catalogue: RefCell<Rc<Catalogue>>,
}

impl Spaces {
    pub fn start(folder: &Path, waker: Waker, opener: Rc<Opener>) -> Self {
        let path = folder.join(FILE);
        let (spaces, file) = match load_or_back_up(&path) {
            Ok(spaces) => (spaces, Some(path)),
            Err(error) => {
                eprintln!("ledge: the spaces will not be saved: {error}");
                (None, None)
            }
        };
        let work = move |requests: &Receiver<Request>, reporter: &Reporter<Update>| {
            run(file.as_ref(), requests, reporter);
        };
        Self {
            opener,
            worker: Worker::start("spaces", waker, work).writing(),
            list: RefCell::new(spaces.unwrap_or_else(ready_made)),
            current: Cell::new(None),
            awaited: Cell::new(None),
            catalogue: RefCell::default(),
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            match update {
                Update::Catalogue(catalogue) => {
                    self.catalogue.replace(Rc::new(catalogue));
                }
                Update::Captured(receiving, windows) => {
                    if self.awaited.get() == Some(receiving) {
                        self.awaited.set(None);
                        self.receive(receiving, windows);
                    }
                }
            }
        }
    }

    pub fn list(&self) -> Vec<Space> {
        self.list.borrow().clone()
    }

    pub const fn current(&self) -> Option<usize> {
        self.current.get()
    }

    /// What the open space wants of the notifications.
    pub fn notifications(&self) -> SpaceNotifications {
        let spaces = self.list.borrow();
        let open = self.current.get().and_then(|index| spaces.get(index));
        open.map_or(SpaceNotifications::Show, |space| space.notifications)
    }

    pub fn catalogue(&self) -> Rc<Catalogue> {
        Rc::clone(&self.catalogue.borrow())
    }

    pub fn read_catalogue(&self) {
        self.send(Request::ReadCatalogue);
    }

    /// Fills a space with the windows on the screens, once they are read.
    pub fn capture(&self, receiving: Receiving) {
        self.awaited.set(Some(receiving));
        self.send(Request::Capture(receiving));
    }

    /// Returns false for a space without windows: there is nothing to open.
    pub fn open(&self, index: usize) -> bool {
        let opening = self.list.borrow().get(index).and_then(|space| {
            (!space.windows.is_empty()).then(|| Opening {
                name: space.name.clone(),
                windows: space.windows.clone(),
            })
        });
        let Some(opening) = opening else {
            return false;
        };
        self.current.set(Some(index));
        self.opener.open(opening);
        true
    }

    /// Opens the space of a digit. Returns false when it has none, or no window.
    pub fn open_number(&self, number: SpaceNumber) -> bool {
        let index = {
            let spaces = self.list.borrow();
            spaces.iter().position(|space| space.number == Some(number))
        };
        index.is_some_and(|index| self.open(index))
    }

    /// An empty name keeps the former one.
    pub fn rename(&self, index: usize, name: &str) {
        let name = sanitize(name, NAME_LIMIT);
        if !name.trim().is_empty() {
            self.change(index, |space| space.name = name);
        }
    }

    pub fn toggle_notifications(&self, index: usize) {
        self.change(index, |space| {
            space.notifications = match space.notifications {
                SpaceNotifications::Show => SpaceNotifications::Hold,
                SpaceNotifications::Hold => SpaceNotifications::Show,
            };
        });
    }

    /// Adds an app or a page on the primary screen.
    pub fn add(&self, index: usize, target: Target) {
        if let Some(display) = displays().first() {
            self.change(index, |space| {
                add_window(&mut space.windows, target, String::new(), &display.screen);
            });
        }
    }

    pub fn remove_window(&self, index: usize, window: usize) {
        self.change(index, |space| {
            if window < space.windows.len() {
                space.windows.remove(window);
            }
        });
    }

    pub fn remove(&self, index: usize) {
        {
            let mut spaces = self.list.borrow_mut();
            if index >= spaces.len() {
                return;
            }
            spaces.remove(index);
        }
        // The spaces that follow have new positions.
        self.awaited.set(None);
        self.current.set(match self.current.get() {
            Some(current) if current == index => None,
            Some(current) if current > index => Some(current - 1),
            current => current,
        });
        self.save();
    }

    fn receive(&self, receiving: Receiving, windows: Vec<SavedWindow>) {
        match receiving {
            Receiving::Space(index) => self.change(index, |space| space.windows = windows),
            Receiving::NewSpace => {
                {
                    let mut spaces = self.list.borrow_mut();
                    let name = format!("Space {}", spaces.len() + 1);
                    let number = first_free_number(&spaces);
                    spaces.push(Space {
                        name,
                        number,
                        windows,
                        notifications: SpaceNotifications::default(),
                    });
                    self.current.set(Some(spaces.len() - 1));
                }
                self.save();
            }
        }
    }

    fn change(&self, index: usize, change: impl FnOnce(&mut Space)) {
        if let Some(space) = self.list.borrow_mut().get_mut(index) {
            change(space);
        }
        self.save();
    }

    fn save(&self) {
        self.send(Request::Save(self.list()));
    }

    fn send(&self, request: Request) {
        if !self.worker.send(request) {
            eprintln!("ledge: the thread of the spaces has stopped");
        }
    }
}

/// Without a file the spaces last until Ledge closes.
fn run(file: Option<&PathBuf>, requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    while let Wake::Request(request) = wait(requests, None) {
        let update = match request {
            Request::Save(spaces) => {
                if let Some(Err(error)) = file.map(|file| save_json(file, &spaces)) {
                    eprintln!("ledge: cannot save the spaces: {error}");
                }
                continue;
            }
            Request::ReadCatalogue => Update::Catalogue(Catalogue::read()),
            Request::Capture(receiving) => match capture(&Catalogue::read(), &displays()) {
                Ok(windows) => Update::Captured(receiving, windows),
                Err(error) => {
                    eprintln!("ledge: cannot read the open windows: {error}");
                    continue;
                }
            },
        };
        if !reporter.report(update) {
            return;
        }
    }
}
