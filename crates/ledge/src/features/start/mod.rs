//! Start: apps, files, pages of Windows Settings, panels of Ledge and sums from one field.

mod target;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    rc::Rc,
};

use ledge_core::{
    identity,
    store::{load_json, save_json},
    switch::Switch,
};
use ledge_win::{
    apps::{App, Icon},
    canvas::{Canvas, Image},
    clipboard,
    files::FoundFile,
    shell::Waker,
};

use super::{
    PanelKind,
    document::Document,
    outbox::{Outbox, Request},
};
use crate::{preferences::Preferences, worker::Worker};
use target::{Catalogue, Target, Uses};
use view::COLUMNS;
pub use view::StartView;
use worker::{FoundFiles, ShellRequest, ShellUpdate, serve_files, serve_shell};

const USES_FILE: &str = "start-uses.json";

/// The icon of a target, from the first time it is drawn.
enum IconState {
    Asked,
    Pixels(Icon),
    Ready(Image),
    Missing,
}

pub struct Start {
    preferences: Rc<Preferences>,
    outbox: Rc<Outbox>,
    apps: RefCell<Vec<App>>,
    catalogue: RefCell<Catalogue>,
    /// The query of the last search on the disk, with its files.
    found: RefCell<FoundFiles>,
    icons: RefCell<HashMap<String, IconState>>,
    uses: RefCell<Uses>,
    saved_uses: Document<Uses>,
    shell: Worker<ShellRequest, ShellUpdate>,
    files: Worker<String, FoundFiles>,
    /// Changes when something new can be shown.
    revision: Cell<u32>,
    /// The switch of the settings, as last applied.
    switch: Cell<Switch>,
}

impl Start {
    pub fn open(
        folder: &Path,
        waker: Waker,
        preferences: &Rc<Preferences>,
        outbox: &Rc<Outbox>,
    ) -> Self {
        let (uses, saved_uses) =
            Document::open(&folder.join(USES_FILE), waker, (load_json, save_json));
        Self {
            preferences: Rc::clone(preferences),
            outbox: Rc::clone(outbox),
            apps: RefCell::default(),
            catalogue: RefCell::default(),
            found: RefCell::new(FoundFiles {
                query: String::new(),
                files: Vec::new(),
            }),
            icons: RefCell::default(),
            uses: RefCell::new(uses),
            saved_uses,
            shell: Worker::start("start", waker, serve_shell),
            files: Worker::start("file search", waker, serve_files),
            revision: Cell::new(0),
            switch: Cell::new(Switch::Off),
        }
    }

    /// Reads the apps as soon as Start is switched on, so that they are there when it opens.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch && switch.is_on() {
            self.ask(ShellRequest::Apps);
        }
    }

    /// Takes what the workers reported.
    pub fn poll(&self) {
        for update in self.shell.updates() {
            match update {
                ShellUpdate::Apps(apps) => {
                    self.apps.replace(apps);
                    self.index();
                }
                ShellUpdate::Icon(key, icon) => {
                    let state = icon.map_or(IconState::Missing, IconState::Pixels);
                    self.icons.borrow_mut().insert(key, state);
                }
            }
            self.revision.set(self.revision.get().wrapping_add(1));
        }
        if let Some(found) = self.files.updates().last() {
            self.found.replace(found);
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    pub const fn revision(&self) -> u32 {
        self.revision.get()
    }

    /// The panel opens: what may have changed since the last time is read again.
    fn prepare(&self) {
        self.index();
        self.ask(ShellRequest::Apps);
    }

    /// The panel has closed: the icons are the only heavy part.
    fn rest(&self) {
        self.icons.borrow_mut().clear();
    }

    fn index(&self) {
        let tools = self.tools();
        let catalogue = Catalogue::new(&self.apps.borrow(), &tools, &self.uses.borrow());
        self.catalogue.replace(catalogue);
    }

    /// The panels that are switched on.
    fn tools(&self) -> Vec<PanelKind> {
        super::tools::available_tools(&self.preferences.get()).collect()
    }

    /// The first tools, on one line: the others are found by their name.
    fn main_tools(&self) -> Vec<PanelKind> {
        let mut tools = self.tools();
        tools.truncate(COLUMNS);
        tools
    }

    fn search(&self, query: &str, limit: usize) -> Vec<Target> {
        let found = self.found.borrow();
        let files: &[FoundFile] = if found.query == query {
            &found.files
        } else {
            &[]
        };
        self.catalogue
            .borrow()
            .search(query, files, &self.uses.borrow(), limit)
    }

    fn search_files(&self, query: &str) {
        if !self.files.send(query.to_owned()) {
            eprintln!("ledge: the search of files has stopped");
        }
    }

    fn pinned(&self) -> Vec<Target> {
        let apps = self.apps.borrow();
        let preferences = self.preferences.get();
        preferences
            .pinned_apps
            .iter()
            .filter_map(|pinned| apps.iter().find(|app| pinned.is_same_app(&id_of(app))))
            .cloned()
            .map(Target::App)
            .collect()
    }

    fn is_pinned(&self, app: &App) -> bool {
        let id = id_of(app);
        let preferences = self.preferences.get();
        preferences
            .pinned_apps
            .iter()
            .any(|pinned| pinned.is_same_app(&id))
    }

    fn toggle_pin(&self, app: &App) {
        let id = id_of(app);
        let was_pinned = self.is_pinned(app);
        self.preferences.change(|settings| {
            if was_pinned {
                settings
                    .pinned_apps
                    .retain(|pinned| !pinned.is_same_app(&id));
            } else {
                settings.pinned_apps.push(id);
            }
        });
    }

    /// Opens a target; the result of a sum is copied.
    fn launch(&self, target: &Target) {
        match target {
            Target::Sum(result) => copy(&result.to_plain()),
            Target::Tool(panel) => self.outbox.push(Request::Open(*panel)),
            Target::App(_) | Target::Page(_) | Target::File(_) => {
                self.ask(ShellRequest::Launch(target.clone()));
            }
        }
        if !matches!(target, Target::Sum(_)) {
            *self.uses.borrow_mut().entry(target.key()).or_insert(0) += 1;
            self.saved_uses.save(self.uses.borrow().clone());
        }
    }

    /// The icon, or `None` while Windows prepares it and when there is none.
    fn icon(&self, canvas: &Canvas<'_>, target: &Target) -> Option<Image> {
        if !matches!(target, Target::App(_) | Target::File(_)) {
            return None;
        }
        let key = target.key();
        let mut icons = self.icons.borrow_mut();
        let state = icons.entry(key).or_insert_with(|| {
            self.ask(ShellRequest::Icon(target.clone()));
            IconState::Asked
        });
        if let IconState::Pixels(icon) = state {
            *state = canvas
                .load_image(&icon.pixels, icon.width, icon.height)
                .map_or(IconState::Missing, IconState::Ready);
        }
        match state {
            IconState::Ready(image) => Some(image.clone()),
            IconState::Asked | IconState::Pixels(_) | IconState::Missing => None,
        }
    }

    fn ask(&self, request: ShellRequest) {
        if !self.shell.send(request) {
            eprintln!("ledge: the thread of Start has stopped");
        }
    }
}

fn id_of(app: &App) -> identity::AppId {
    identity::AppId(app.id.0.clone())
}

fn copy(text: &str) {
    if let Err(error) = clipboard::set_text(text) {
        eprintln!("ledge: cannot copy: {error}");
    }
}
