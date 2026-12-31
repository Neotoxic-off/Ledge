//! What the user does with an app of the bar, besides going to its windows.

mod view;
mod worker;

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::{
    identity::AppId,
    settings::{Feature, Settings},
    switch::Switch,
    window_rules::Effects,
};
use ledge_win::{shell::Waker, windows_list};

use super::spaces::Spaces;
use crate::{
    alarm::Alarm,
    bar::Percent,
    desktop::{AppKey, BarApp},
    preferences::Preferences,
    worker::Worker,
};
pub use view::AppMenuView;
use worker::{Request, SoundOwner, Update};

/// How long the volume stays on the icon after the last turn of the wheel.
const READOUT: Duration = Duration::from_millis(1500);

/// The volume of an app that the user is changing.
#[derive(Debug, Clone, PartialEq)]
pub struct Readout {
    pub app: AppKey,
    /// `None` when the app plays nothing.
    pub volume: Option<Percent>,
}

pub struct Apps {
    preferences: Rc<Preferences>,
    spaces: Rc<Spaces>,
    alarm: Rc<Alarm>,
    worker: Worker<Request, Update>,
    readout: RefCell<Option<(Readout, Instant)>>,
    /// The app of the menu.
    chosen: RefCell<Option<BarApp>>,
    /// Its recent files, the latest first. They are private: never write them to a log.
    recent: RefCell<Vec<PathBuf>>,
}

impl Apps {
    pub fn start(
        waker: Waker,
        preferences: &Rc<Preferences>,
        spaces: &Rc<Spaces>,
        alarm: &Rc<Alarm>,
    ) -> Self {
        Self {
            preferences: Rc::clone(preferences),
            spaces: Rc::clone(spaces),
            alarm: Rc::clone(alarm),
            worker: Worker::start("apps", waker, worker::run),
            readout: RefCell::default(),
            chosen: RefCell::default(),
            recent: RefCell::default(),
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            match update {
                Update::Volume(app, volume) => {
                    let until = Instant::now() + READOUT;
                    let volume = volume.map(|volume| Percent::of(f64::from(volume.value())));
                    self.readout.replace(Some((Readout { app, volume }, until)));
                    self.alarm.ring_at(until);
                }
                Update::Recent(app, files) => {
                    if self.chosen_id().as_ref() == Some(&app) {
                        self.recent.replace(files);
                    }
                }
            }
        }
    }

    pub fn readout(&self) -> Option<Readout> {
        let readout = self.readout.borrow();
        let (shown, until) = readout.as_ref()?;
        (Instant::now() < *until).then(|| shown.clone())
    }

    /// Starts an app, or one more instance of it.
    pub fn launch(&self, app: &BarApp) {
        if let Some(id) = &app.id {
            self.worker.request(Request::Launch(id.clone()));
        }
    }

    pub fn open_files(&self, app: &BarApp, files: Vec<PathBuf>) {
        if let Some(id) = &app.id {
            self.worker.request(Request::Open(id.clone(), files));
        }
    }

    /// Positive steps are louder.
    pub fn change_volume(&self, app: &BarApp, steps: f32) {
        self.worker.request(Request::ChangeVolume {
            app: app.key.clone(),
            owner: SoundOwner {
                processes: app.processes.clone(),
                programs: app.programs.clone(),
            },
            steps,
        });
    }

    /// Prepares the menu of an app. Returns false when it was already about this one.
    pub fn choose(&self, app: BarApp) -> bool {
        let is_other = self
            .chosen
            .borrow()
            .as_ref()
            .is_none_or(|known| known.key != app.key);
        self.recent.replace(Vec::new());
        if let Some(id) = &app.id {
            let shell_id = self.spaces.catalogue().shell_id(id);
            self.worker
                .request(Request::ReadRecent(id.clone(), shell_id));
        }
        self.chosen.replace(Some(app));
        is_other
    }

    fn chosen(&self) -> Option<BarApp> {
        self.chosen.borrow().clone()
    }

    fn chosen_id(&self) -> Option<AppId> {
        self.chosen.borrow().as_ref()?.id.clone()
    }

    fn recent(&self) -> Vec<PathBuf> {
        self.recent.borrow().clone()
    }

    /// `None` when windows do not share the screen by themselves, or when Windows hides the app.
    fn tiled(&self, app: &BarApp) -> Option<Switch> {
        let settings = self.preferences.get();
        let is_automatic = settings.feature(Feature::AutoTiling).is_on();
        let id = app.id.as_ref().filter(|_| is_automatic)?;
        Some(Switch::from(!settings.is_never_tiled(id)))
    }

    fn toggle_tiled(&self, app: &BarApp) {
        if let Some(id) = &app.id {
            self.preferences
                .change(|settings| settings.toggle_tiled(id));
        }
    }

    fn rule_of(&self, app: &AppId) -> Effects {
        self.preferences.get().rule_of(app)
    }

    fn set_rule(&self, app: &AppId, effects: Effects) {
        self.preferences
            .change(|settings| settings.set_rule(app, effects));
    }

    fn toggle_pin(&self, app: &BarApp) {
        if let Some(id) = &app.id {
            self.preferences.change(|settings| toggle_pin(settings, id));
        }
    }
}

/// Asks every window to close, like the user would. An app can still ask what to save.
fn close_all(app: &BarApp) {
    for window in &app.windows {
        if let Err(error) = windows_list::close(*window) {
            eprintln!("ledge: cannot close a window: {error}");
        }
    }
}

fn toggle_pin(settings: &mut Settings, app: &AppId) {
    let before = settings.pinned_apps.len();
    settings.pinned_apps.retain(|pin| !pin.is_same_app(app));
    if settings.pinned_apps.len() == before {
        settings.pinned_apps.push(app.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_pinned_once_and_unpinned() {
        let app = |id: &str| AppId(id.to_owned());
        let mut settings = Settings::default();
        toggle_pin(&mut settings, &app("Vendor.Editor"));
        toggle_pin(&mut settings, &app("Vendor.Paint"));
        assert_eq!(
            settings.pinned_apps,
            [app("Vendor.Editor"), app("Vendor.Paint")]
        );
        toggle_pin(&mut settings, &app("vendor.editor"));
        assert_eq!(settings.pinned_apps, [app("Vendor.Paint")]);
    }
}
