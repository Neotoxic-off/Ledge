//! Groups windows by application, after those that are pinned.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use ledge_core::identity::AppId;
use ledge_win::{
    apps,
    canvas::Image,
    process::ProcessId,
    tray::AppProgress,
    windows_list::{WindowId, WindowInfo},
};

use crate::features::{AppSigns, Badge, Catalogue, WindowSign};

/// What makes two windows belong to the same application.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppKey {
    Pinned(AppId),
    Id(apps::AppId),
    Program(PathBuf),
    /// Windows hides the program: the window stands alone.
    Window(WindowId),
}

impl From<&WindowInfo> for AppKey {
    fn from(window: &WindowInfo) -> Self {
        match (&window.app, &window.program) {
            (Some(id), _) => Self::Id(id.clone()),
            (None, Some(program)) => Self::Program(program.clone()),
            (None, None) => Self::Window(window.id),
        }
    }
}

/// How an application stands on the desktop. One without windows is in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Background,
    Focused,
    /// This window asks for attention.
    Asking(WindowId),
}

/// One application of the bar.
#[derive(Clone)]
pub struct BarApp {
    pub key: AppKey,
    /// What starts it again, when Ledge knows it.
    pub id: Option<AppId>,
    /// The name of the app, or the title of its first window.
    pub name: String,
    pub icon: Option<Image>,
    /// The last used first.
    pub windows: Vec<WindowId>,
    /// Those that own its windows.
    pub processes: Vec<ProcessId>,
    pub programs: Vec<PathBuf>,
    pub state: AppState,
    /// The one to know first, when several windows are at work.
    pub progress: Option<AppProgress>,
    /// The one of the last used window that has one.
    pub badge: Option<Badge>,
}

impl PartialEq for BarApp {
    fn eq(&self, other: &Self) -> bool {
        // The icon follows from the key once it is there.
        (&self.key, &self.id, &self.name, &self.windows, self.state)
            == (
                &other.key,
                &other.id,
                &other.name,
                &other.windows,
                other.state,
            )
            && self.icon.is_some() == other.icon.is_some()
            && (self.progress, &self.badge) == (other.progress, &other.badge)
    }
}

impl BarApp {
    fn pinned(app: &AppId, catalogue: &Catalogue) -> Self {
        Self {
            id: Some(app.clone()),
            name: catalogue.name(app),
            ..Self::closed(AppKey::Pinned(app.clone()))
        }
    }

    fn of(window: &WindowInfo, catalogue: &Catalogue) -> Self {
        let id = catalogue.identity(window);
        Self {
            name: id
                .as_ref()
                .map_or_else(|| name_of(window), |id| catalogue.name(id)),
            id,
            ..Self::closed(AppKey::from(window))
        }
    }

    const fn closed(key: AppKey) -> Self {
        Self {
            key,
            id: None,
            name: String::new(),
            icon: None,
            windows: Vec::new(),
            processes: Vec::new(),
            programs: Vec::new(),
            state: AppState::Background,
            progress: None,
            badge: None,
        }
    }

    pub const fn pin(&self) -> Option<&AppId> {
        match &self.key {
            AppKey::Pinned(app) => Some(app),
            _ => None,
        }
    }

    fn owns(&self, window: &WindowInfo, catalogue: &Catalogue) -> bool {
        match &self.key {
            AppKey::Pinned(app) => catalogue.owns(app, window),
            key => *key == AppKey::from(window),
        }
    }

    fn show(&mut self, sign: &WindowSign) {
        if let Some(new) = sign.progress
            && self.progress.is_none_or(|known| comes_first(new, known))
        {
            self.progress = Some(new);
        }
        if self.badge.is_none() {
            self.badge.clone_from(&sign.badge);
        }
    }

    fn take(&mut self, window: &WindowInfo, attention: &Attention<'_>) {
        self.windows.push(window.id);
        if !self.processes.contains(&window.process) {
            self.processes.push(window.process);
            self.programs.extend(window.program.clone());
        }
        if let Some(sign) = attention.signs.get(&window.id) {
            self.show(sign);
        }
        if attention.flashing.contains(&window.id) {
            self.state = AppState::Asking(window.id);
        } else if attention.foreground == Some(window.id) && self.state == AppState::Background {
            self.state = AppState::Focused;
        }
    }
}

/// Whether `new` is more important to know than `known`: a worse state, else what is less advanced.
fn comes_first(new: AppProgress, known: AppProgress) -> bool {
    new.state > known.state || (new.state == known.state && new.percent < known.percent)
}

/// The windows that have, or want, the user.
pub struct Attention<'a> {
    pub foreground: Option<WindowId>,
    pub flashing: &'a HashSet<WindowId>,
    pub signs: &'a AppSigns,
}

/// Pinned applications come first, in their order. The others keep their place, whatever their
/// screen, and new ones go to the end.
pub fn group(
    previous: &[BarApp],
    (pinned, catalogue): (&[AppId], &Catalogue),
    windows: &[WindowInfo],
    attention: &Attention<'_>,
) -> Vec<BarApp> {
    let known = previous
        .iter()
        .filter(|app| app.pin().is_none())
        .map(|app| BarApp {
            id: app.id.clone(),
            name: app.name.clone(),
            ..BarApp::closed(app.key.clone())
        });
    let mut apps: Vec<BarApp> = pinned
        .iter()
        .map(|app| BarApp::pinned(app, catalogue))
        .chain(known)
        .collect();
    for window in windows {
        let owner = apps.iter().position(|app| app.owns(window, catalogue));
        let index = owner.unwrap_or_else(|| {
            apps.push(BarApp::of(window, catalogue));
            apps.len() - 1
        });
        apps[index].take(window, attention);
    }
    apps.retain(|app| app.pin().is_some() || !app.windows.is_empty());
    apps
}

fn name_of(window: &WindowInfo) -> String {
    window
        .program
        .as_deref()
        .and_then(Path::file_stem)
        .map_or_else(
            || window.title.clone(),
            |stem| stem.to_string_lossy().into_owned(),
        )
}

/// What a click on an application does to its windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Minimise(WindowId),
    Show(WindowId),
}

/// Goes to the window that asks for attention, or brings the application forward. When it already
/// is, minimises its only window or goes to its next one. `None` when it has no window.
pub fn next_step(app: &BarApp, foreground: Option<WindowId>) -> Option<Step> {
    if let AppState::Asking(window) = app.state {
        return Some(Step::Show(window));
    }
    let current = app.windows.iter().position(|&id| Some(id) == foreground);
    match (current, app.windows.as_slice()) {
        (Some(_), &[only]) => Some(Step::Minimise(only)),
        (Some(index), windows) => Some(Step::Show(windows[(index + 1) % windows.len()])),
        (None, &[first, ..]) => Some(Step::Show(first)),
        (None, []) => None,
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::{process::Elevation, tray::ProgressState, windows_list::WindowState};

    use super::*;

    const EDITOR: &str = r"C:\Editor\editor.exe";
    const PAINT: &str = r"C:\Paint\paint.exe";

    fn window(number: u32, program: &str) -> WindowInfo {
        WindowInfo {
            id: WindowId::from_number(number),
            title: format!("Window {number}"),
            process: ProcessId(number),
            program: Some(PathBuf::from(program)),
            app: None,
            monitor: None,
            state: WindowState::Normal,
            elevation: Elevation::Standard,
        }
    }

    fn grouped(pinned: &[&str], windows: &[WindowInfo], flashing: &[u32]) -> Vec<BarApp> {
        let pinned: Vec<AppId> = pinned.iter().map(|id| AppId((*id).to_owned())).collect();
        let flashing = flashing.iter().copied().map(WindowId::from_number);
        let attention = Attention {
            foreground: Some(WindowId::from_number(1)),
            flashing: &flashing.collect(),
            signs: &AppSigns::default(),
        };
        group(
            &[],
            (pinned.as_slice(), &Catalogue::default()),
            windows,
            &attention,
        )
    }

    #[test]
    fn pinned_apps_come_first_and_stay_without_windows() {
        let windows = [window(1, PAINT), window(2, EDITOR), window(3, EDITOR)];
        let apps = grouped(&[EDITOR, r"C:\Mail\mail.exe"], &windows, &[]);
        let shown: Vec<(&str, usize)> = apps
            .iter()
            .map(|app| (app.name.as_str(), app.windows.len()))
            .collect();
        assert_eq!(shown, [("editor", 2), ("mail", 0), ("paint", 1)]);
        assert_eq!(apps[1].id, Some(AppId(r"C:\Mail\mail.exe".to_owned())));
        assert_eq!(apps[2].state, AppState::Focused);
        assert_eq!(apps[0].processes, [ProcessId(2), ProcessId(3)]);
    }

    #[test]
    fn a_window_that_asks_comes_before_the_focus() {
        let windows = [window(1, EDITOR), window(2, EDITOR)];
        let apps = grouped(&[], &windows, &[2]);
        let asking = WindowId::from_number(2);
        assert_eq!(apps[0].state, AppState::Asking(asking));
        assert_eq!(next_step(&apps[0], None), Some(Step::Show(asking)));
    }

    #[test]
    fn the_worst_progress_of_an_app_is_shown() {
        let progress = |state, percent| Some(AppProgress { state, percent });
        let shown = |signs: &[Option<AppProgress>]| {
            let mut app = BarApp::closed(AppKey::Program(PathBuf::from(EDITOR)));
            for sign in signs {
                app.show(&WindowSign {
                    progress: *sign,
                    badge: None,
                });
            }
            app.progress
        };
        let (paused, failed) = (
            progress(ProgressState::Paused, 80),
            progress(ProgressState::Failed, 90),
        );
        let normal = |percent| progress(ProgressState::Normal, percent);
        assert_eq!(shown(&[normal(10), paused, None]), paused);
        assert_eq!(shown(&[failed, paused, normal(10)]), failed);
        assert_eq!(shown(&[normal(60), normal(20)]), normal(20));
        assert_eq!(shown(&[None]), None);
    }

    #[test]
    fn a_click_shows_minimises_or_goes_on() {
        let first = WindowId::from_number(1);
        let one = &grouped(&[], &[window(1, EDITOR)], &[])[0];
        assert_eq!(next_step(one, Some(first)), Some(Step::Minimise(first)));
        assert_eq!(next_step(one, None), Some(Step::Show(first)));
        let two = &grouped(&[], &[window(1, EDITOR), window(2, EDITOR)], &[])[0];
        let second = WindowId::from_number(2);
        assert_eq!(next_step(two, Some(first)), Some(Step::Show(second)));
        assert_eq!(next_step(two, Some(second)), Some(Step::Show(first)));
        let closed = &grouped(&[PAINT], &[], &[])[0];
        assert_eq!(next_step(closed, Some(first)), None);
    }
}
