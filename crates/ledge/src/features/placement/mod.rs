//! Where windows are and where they go: shared by the spaces, the session and the tiling.

mod catalogue;
mod displays;
mod icons;
mod opener;
mod scene;

pub use catalogue::{Catalogue, program_of};
pub use displays::{Display, display_of, displays, rect_of, to_bounds, to_rect};
pub use icons::{AppIcons, IconsVersion};
pub use opener::{Opener, Opening, Progress};

use ledge_core::{
    identity::AppId,
    spaces::{self, Placement, SavedWindow, Target},
    text::{CharLimit, sanitize},
};
use ledge_win::{
    process::Elevation,
    windows_list::{self, WindowId, WindowInfo, WindowState},
};

const STORE_FOLDER: &str = r"\WindowsApps\";
/// A title comes from any program, and only serves to recognise the window.
const TITLE_LIMIT: CharLimit = CharLimit(200);

/// The windows of every screen, with what is needed to open them again. An elevated window is left
/// out: Ledge could neither move it nor start it without a question from Windows.
pub fn capture(catalogue: &Catalogue, displays: &[Display]) -> ledge_win::Result<Vec<SavedWindow>> {
    let windows = windows_list::list()?;
    Ok(windows
        .iter()
        .filter(|window| window.elevation == Elevation::Standard)
        .filter_map(|window| saved(window, catalogue, displays))
        .collect())
}

pub fn title_of(window: &WindowInfo) -> String {
    sanitize(&window.title, TITLE_LIMIT)
}

/// The title, after a word when the window is not on the screen.
pub fn caption(window: &WindowInfo) -> String {
    let title = title_of(window);
    match window.state {
        WindowState::Minimised => format!("Minimised: {title}"),
        _ => title,
    }
}

/// Where the icon of a window comes from. The programs of the Store have no icon of their own: the
/// app they declare has it.
pub fn icon_source(window: &WindowInfo) -> Option<AppId> {
    let declared = window.app.as_ref().map(|app| AppId(app.0.clone()));
    let program = window.program.as_ref().map(|path| path.to_string_lossy());
    match (program, declared) {
        (Some(program), Some(app)) if program.contains(STORE_FOLDER) => Some(app),
        (Some(program), _) => Some(AppId(program.into_owned())),
        (None, declared) => declared,
    }
}

/// The app that a saved window starts; `None` for a web page.
pub const fn app_of(target: &Target) -> Option<&AppId> {
    match target {
        Target::App { id, .. } => Some(id),
        Target::WebPage { .. } => None,
    }
}

/// `None` for a window that closed meanwhile, or that no program can open again.
fn saved(window: &WindowInfo, catalogue: &Catalogue, displays: &[Display]) -> Option<SavedWindow> {
    let display = window
        .monitor
        .as_ref()
        .and_then(|name| displays.iter().find(|one| one.screen.monitor.0 == *name))?;
    let bounds = windows_list::normal_bounds(window.id).ok()?;
    let state = match window.state {
        WindowState::Normal => spaces::WindowState::Normal,
        WindowState::Minimised => spaces::WindowState::Minimized,
        WindowState::Maximised => spaces::WindowState::Maximized,
    };
    Some(SavedWindow {
        target: Target::App {
            id: catalogue.identity(window)?,
            arguments: Vec::new(),
        },
        title: title_of(window),
        placement: Placement::new(
            display.screen.monitor.clone(),
            state,
            to_rect(bounds),
            display.screen.work_area,
        ),
    })
}

/// Puts a window where it was saved. Without its screen it goes to the primary one.
fn put(window: WindowId, placement: &Placement, displays: &[Display]) -> ledge_win::Result<()> {
    let Some(place) = rect_of(placement, displays) else {
        return Ok(());
    };
    windows_list::move_to(window, to_bounds(place))?;
    match placement.state {
        spaces::WindowState::Normal => Ok(()),
        spaces::WindowState::Maximized => windows_list::maximise(window),
        spaces::WindowState::Minimized => windows_list::minimise(window),
    }
}
