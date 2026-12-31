//! One opening: which windows are there, which must start, and where each one goes.

use std::{
    collections::HashSet,
    path::Path,
    sync::mpsc::Receiver,
    thread,
    time::{Duration, Instant},
};

use ledge_core::{
    identity::{AppId, WindowHandle},
    spaces::{self, OpenWindow, Placement, SavedWindow, Target, WindowAction, plan},
};
use ledge_win::{
    apps::{self, LaunchTarget},
    windows_list::{self, Sizing, WindowId, WindowInfo},
};

use super::{
    Catalogue, Display, Opening, Progress, app_of, catalogue::program_of, displays, put, rect_of,
    title_of, to_rect,
};
use crate::worker::Reporter;

const LOOK_AGAIN: Duration = Duration::from_millis(100);
const APP_PATIENCE: Duration = Duration::from_secs(20);
/// A page often opens in a tab of a window that is already there.
const PAGE_PATIENCE: Duration = Duration::from_secs(4);
/// Many programs move their window once more, just after it appears.
const SETTLING: Duration = Duration::from_secs(1);

/// What the desktop looks like during one opening.
pub struct Scene {
    catalogue: Catalogue,
    displays: Vec<Display>,
    /// The windows that were there before, or that have their place.
    known: HashSet<WindowId>,
    placed: Vec<(WindowId, Placement)>,
    problems: Vec<String>,
}

impl Scene {
    pub fn read() -> Self {
        Self {
            catalogue: Catalogue::read(),
            displays: displays(),
            known: HashSet::new(),
            placed: Vec::new(),
            problems: Vec::new(),
        }
    }

    /// Returns the request that interrupted this one.
    pub fn open(
        mut self,
        opening: &Opening,
        requests: &Receiver<Opening>,
        reporter: &Reporter<Progress>,
    ) -> Option<Opening> {
        let windows = open_windows();
        self.known.extend(windows.iter().map(|window| window.id));
        let actions = self.plan(&opening.windows, &windows);
        for (done, (saved, action)) in opening.windows.iter().zip(actions).enumerate() {
            let step = Progress::Step {
                name: opening.name.clone(),
                window: self.name(saved),
                done,
                total: opening.windows.len(),
            };
            if !reporter.report(step) {
                return None;
            }
            match action {
                Some(window) => {
                    self.place(window, saved);
                    if saved.placement.state != spaces::WindowState::Minimized {
                        // It may be behind others. Windows may refuse, and it is in place anyway.
                        let _is_in_front = windows_list::focus(window);
                    }
                }
                None => self.launch(saved),
            }
            if let Ok(newer) = requests.try_recv() {
                return Some(newer);
            }
        }
        self.settle();
        // Nobody listens any more once Ledge closes.
        let _is_heard = reporter.report(Progress::Finished {
            name: opening.name.clone(),
            problems: self.problems,
        });
        None
    }

    /// The open window to use for each saved one, or `None` to start it.
    fn plan(&self, saved: &[SavedWindow], windows: &[WindowInfo]) -> Vec<Option<WindowId>> {
        // The plan names each window by its position in the list.
        let open: Vec<OpenWindow> = windows
            .iter()
            .zip(0_isize..)
            .filter_map(|(window, position)| {
                Some(OpenWindow {
                    handle: WindowHandle(position),
                    app: self.app_of(saved, window)?,
                    title: title_of(window),
                })
            })
            .collect();
        let window_at = |handle: WindowHandle| {
            let position = usize::try_from(handle.0).ok()?;
            windows.get(position).map(|window| window.id)
        };
        plan(saved, &open)
            .into_iter()
            .map(|action| match action {
                WindowAction::Reuse(handle) => window_at(handle),
                WindowAction::Launch => None,
            })
            .collect()
    }

    /// The name that the saved windows use for the app of an open one.
    fn app_of(&self, saved: &[SavedWindow], window: &WindowInfo) -> Option<AppId> {
        saved
            .iter()
            .filter_map(|saved| app_of(&saved.target))
            .find(|app| self.catalogue.owns(app, window))
            .cloned()
            .or_else(|| self.catalogue.identity(window))
    }

    fn launch(&mut self, saved: &SavedWindow) {
        let name = self.name(saved);
        if let Some(app) = app_of(&saved.target)
            && !self.catalogue.is_installed(app)
        {
            self.problems.push(format!("{name} is no longer installed"));
            return;
        }
        if let Err(error) = start(&saved.target) {
            self.problems.push(format!("{name} did not start: {error}"));
            return;
        }
        match (self.wait_for_window(&saved.target), &saved.target) {
            (Some(window), _) => self.place(window, saved),
            // The page is in a tab of a window that stays where it is.
            (None, Target::WebPage { .. }) => {}
            (None, Target::App { .. }) => {
                self.problems.push(format!("{name} opened no window"));
            }
        }
    }

    /// Waits for a window that was not there before.
    fn wait_for_window(&self, target: &Target) -> Option<WindowId> {
        let patience = match target {
            Target::App { .. } => APP_PATIENCE,
            Target::WebPage { .. } => PAGE_PATIENCE,
        };
        let start = Instant::now();
        while start.elapsed() < patience {
            thread::sleep(LOOK_AGAIN);
            // A window of a fixed size is often a splash screen, soon replaced by the real one.
            let accepts_fixed = start.elapsed() > patience / 2;
            let found = open_windows().into_iter().find(|window| {
                !self.known.contains(&window.id)
                    && self.is_window_of(target, window)
                    && (accepts_fixed || windows_list::sizing(window.id) == Sizing::Resizable)
            });
            if let Some(window) = found {
                return Some(window.id);
            }
        }
        None
    }

    fn is_window_of(&self, target: &Target, window: &WindowInfo) -> bool {
        app_of(target).is_none_or(|app| self.catalogue.owns(app, window))
    }

    fn place(&mut self, window: WindowId, saved: &SavedWindow) {
        self.known.insert(window);
        match put(window, &saved.placement, &self.displays) {
            Ok(()) => self.placed.push((window, saved.placement.clone())),
            Err(error) => {
                let name = self.name(saved);
                self.problems
                    .push(format!("{name} is not in its place: {error}"));
            }
        }
    }

    /// Puts back the windows that their program moved after they appeared.
    fn settle(&self) {
        thread::sleep(SETTLING);
        for (window, placement) in &self.placed {
            if placement.state != spaces::WindowState::Normal {
                continue;
            }
            let bounds = windows_list::visible_bounds(*window).ok().map(to_rect);
            if bounds.is_some() && bounds != rect_of(placement, &self.displays) {
                // It was already moved once: a second refusal changes nothing for the user.
                let _is_put = put(*window, placement, &self.displays);
            }
        }
    }

    fn name(&self, saved: &SavedWindow) -> String {
        match &saved.target {
            Target::App { id, .. } => self.catalogue.name(id),
            Target::WebPage { url } => url.host().to_owned(),
        }
    }
}

fn open_windows() -> Vec<WindowInfo> {
    windows_list::list().unwrap_or_else(|error| {
        eprintln!("ledge: cannot list the open windows: {error}");
        Vec::new()
    })
}

fn start(target: &Target) -> ledge_win::Result<()> {
    match target {
        Target::App { id, arguments } => {
            let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
            match program_of(id) {
                Some(program) => start_program(program, &arguments),
                None => apps::launch(LaunchTarget::App {
                    id: &apps::AppId(id.0.clone()),
                    arguments: &arguments,
                }),
            }
        }
        Target::WebPage { url } => apps::launch(LaunchTarget::Link(url.as_str())),
    }
}

fn start_program(path: &Path, arguments: &[&str]) -> ledge_win::Result<()> {
    apps::launch(LaunchTarget::File { path, arguments })
}
