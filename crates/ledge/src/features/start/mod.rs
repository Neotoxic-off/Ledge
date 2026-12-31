//! Start: every app of the PC, found by its name.

mod catalogue;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, hash_map::Entry},
    ffi::OsStr,
    path::{Path, PathBuf},
    rc::Rc,
};

use ledge_core::{
    identity,
    store::{load_json, save_json},
    switch::Switch,
    text::fold,
};
use ledge_win::{
    apps::{App, Icon},
    canvas::{Canvas, Image},
    shell::Waker,
};

use super::document::Document;
use crate::{preferences::Preferences, worker::Worker};
use catalogue::{Catalogue, Uses, key_of, most_used};
pub use view::StartView;
use worker::{FoundIcon, ShellRequest, serve_icons, serve_shell};

const USES_FILE: &str = "start-uses.json";

enum IconState {
    Asked,
    Pixels(Icon),
    Ready(Image),
    Missing,
}

pub struct Start {
    preferences: Rc<Preferences>,
    apps: RefCell<Vec<App>>,
    catalogue: RefCell<Catalogue>,
    /// By the key of the app. They are read ahead and kept, so that Start opens complete.
    icons: RefCell<HashMap<String, IconState>>,
    uses: RefCell<Uses>,
    saved_uses: Document<Uses>,
    shell: Worker<ShellRequest, Vec<App>>,
    icon_reader: Worker<App, FoundIcon>,
    /// Changes when something new can be shown.
    revision: Cell<u32>,
    /// The switch of the settings, as last applied.
    switch: Cell<Switch>,
}

impl Start {
    pub fn open(folder: &Path, waker: Waker, preferences: &Rc<Preferences>) -> Self {
        let (uses, saved_uses) =
            Document::open(&folder.join(USES_FILE), waker, (load_json, save_json));
        Self {
            preferences: Rc::clone(preferences),
            apps: RefCell::default(),
            catalogue: RefCell::default(),
            icons: RefCell::default(),
            uses: RefCell::new(uses),
            saved_uses,
            shell: Worker::start("start", waker, serve_shell),
            icon_reader: Worker::start("start icons", waker, serve_icons),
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
        let mut has_news = false;
        if let Some(apps) = self.shell.updates().last()
            && *self.apps.borrow() != apps
        {
            self.read_icons(&apps);
            self.apps.replace(apps);
            self.index();
            has_news = true;
        }
        for found in self.icon_reader.updates() {
            let state = found.icon.map_or(IconState::Missing, IconState::Pixels);
            self.icons.borrow_mut().insert(found.key, state);
            has_news = true;
        }
        if has_news {
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    pub const fn revision(&self) -> u32 {
        self.revision.get()
    }

    /// The panel opens on what is known; what changed since the last time comes right after.
    fn prepare(&self) {
        self.index();
        self.ask(ShellRequest::Apps);
    }

    fn index(&self) {
        let catalogue = Catalogue::new(&self.apps.borrow(), &self.uses.borrow());
        self.catalogue.replace(catalogue);
    }

    fn read_icons(&self, apps: &[App]) {
        let mut icons = self.icons.borrow_mut();
        for app in apps {
            if let Entry::Vacant(place) = icons.entry(key_of(app))
                && self.icon_reader.send(app.clone())
            {
                place.insert(IconState::Asked);
            }
        }
    }

    fn search(&self, query: &str, limit: usize) -> Vec<App> {
        self.catalogue.borrow().search(query, limit)
    }

    /// The pinned apps in the order of the user, then those that are used most. The search finds the others.
    fn home(&self) -> (Vec<App>, Vec<App>) {
        let catalogue = self.catalogue.borrow();
        let preferences = self.preferences.get();
        let pinned: Vec<App> = preferences
            .pinned_apps
            .iter()
            .filter_map(|pin| {
                catalogue
                    .all()
                    .iter()
                    .find(|app| pin.is_same_app(&id_of(app)))
            })
            .cloned()
            .collect();
        let others = catalogue.all().iter().filter(|app| !pinned.contains(app));
        let used = most_used(others, &self.uses.borrow());
        (pinned, used)
    }

    /// Pins the installed apps that these programs or shortcuts start.
    pub fn pin_files(&self, files: &[PathBuf]) {
        let apps = self.apps.borrow();
        let found: Vec<identity::AppId> = files
            .iter()
            .filter_map(|file| apps.iter().find(|app| is_started_by(app, file)))
            .map(id_of)
            .collect();
        self.preferences.change(|settings| {
            for id in found {
                if !settings.pinned_apps.iter().any(|pin| pin.is_same_app(&id)) {
                    settings.pinned_apps.push(id);
                }
            }
        });
    }

    fn toggle_pin(&self, app: &App) {
        let id = id_of(app);
        self.preferences.change(|settings| {
            let pins = &mut settings.pinned_apps;
            let count = pins.len();
            pins.retain(|pinned| !pinned.is_same_app(&id));
            if pins.len() == count {
                pins.push(id);
            }
        });
    }

    fn launch(&self, app: &App) {
        self.ask(ShellRequest::Launch(app.clone()));
        *self.uses.borrow_mut().entry(key_of(app)).or_insert(0) += 1;
        self.saved_uses.save(self.uses.borrow().clone());
    }

    /// The icon, or `None` while Windows prepares it and when there is none.
    fn icon(&self, canvas: &Canvas<'_>, app: &App) -> Option<Image> {
        let mut icons = self.icons.borrow_mut();
        let state = icons.get_mut(&key_of(app))?;
        if let IconState::Pixels(icon) = state {
            *state = canvas
                .load(icon)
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

/// A program is told by its path, and a shortcut by its name, which is the one of the app.
fn is_started_by(app: &App, file: &Path) -> bool {
    let is_shortcut = file
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"));
    if is_shortcut {
        let name = file.file_stem().and_then(OsStr::to_str);
        return name.is_some_and(|name| fold(name) == fold(&app.name));
    }
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    app.program
        .as_deref()
        .is_some_and(|program| lower(program) == lower(file))
}

fn id_of(app: &App) -> identity::AppId {
    identity::AppId(app.id.0.clone())
}

#[cfg(test)]
mod tests {
    use ledge_win::apps::AppId;

    use super::*;

    #[test]
    fn a_dropped_program_or_shortcut_is_matched_to_its_app() {
        let app = App {
            id: AppId("Vendor.Pages".to_owned()),
            name: "Pages".to_owned(),
            program: Some(PathBuf::from(r"C:\Pages\pages.exe")),
        };
        for file in [r"C:\Users\Public\pages.LNK", r"c:\pages\Pages.exe"] {
            assert!(is_started_by(&app, Path::new(file)), "{file}");
        }
        for file in [r"C:\Other\pages.exe", r"C:\Paint.lnk", r"C:\Pages.txt"] {
            assert!(!is_started_by(&app, Path::new(file)), "{file}");
        }
    }
}
