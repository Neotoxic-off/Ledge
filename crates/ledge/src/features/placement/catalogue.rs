//! The installed apps, and which of them a window belongs to.

use std::path::Path;

use ledge_core::identity::AppId;
use ledge_win::{
    apps::{self, App},
    windows_list::WindowInfo,
};

/// The installed apps as they were when it was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
    apps: Vec<App>,
}

impl Catalogue {
    /// Slow: only for worker threads.
    pub fn read() -> Self {
        let apps = apps::list().unwrap_or_else(|error| {
            eprintln!("ledge: cannot list the installed apps: {error}");
            Vec::new()
        });
        Self { apps }
    }

    pub fn apps(&self) -> &[App] {
        &self.apps
    }

    /// The name that can start the app of a window again: the installed app that the window
    /// declares, or its program.
    pub fn identity(&self, window: &WindowInfo) -> Option<AppId> {
        self.identity_of(&Running::from(window))
    }

    /// Whether a window belongs to an app that was saved or picked. An app can be known by its
    /// program or by the name it declares.
    pub fn owns(&self, app: &AppId, window: &WindowInfo) -> bool {
        self.is_app_of(app, &Running::from(window))
    }

    fn identity_of(&self, running: &Running<'_>) -> Option<AppId> {
        let installed = running
            .declared
            .clone()
            .filter(|app| self.find(app).is_some());
        let program = running
            .program
            .map(|path| AppId(path.to_string_lossy().into_owned()));
        installed.or(program).or_else(|| running.declared.clone())
    }

    fn is_app_of(&self, app: &AppId, running: &Running<'_>) -> bool {
        let is_declared = running
            .declared
            .as_ref()
            .is_some_and(|declared| app.is_same_app(declared));
        let program = program_of(app).or_else(|| self.find(app)?.program.as_deref());
        is_declared
            || program
                .zip(running.program)
                .is_some_and(|(wanted, running)| is_same_file(wanted, running))
    }

    /// False once an app is uninstalled.
    pub fn is_installed(&self, app: &AppId) -> bool {
        match program_of(app) {
            Some(program) => program.exists(),
            None => self.find(app).is_some(),
        }
    }

    /// The name under which Windows keeps the recent files of an app.
    pub fn shell_id(&self, app: &AppId) -> apps::AppId {
        let of_program = || {
            let program = program_of(app)?;
            self.apps.iter().find(|installed| {
                let known = installed.program.as_deref();
                known.is_some_and(|known| is_same_file(known, program))
            })
        };
        let installed = self.find(app).or_else(of_program);
        installed.map_or_else(|| apps::AppId(app.0.clone()), |found| found.id.clone())
    }

    /// The name to show for an app.
    pub fn name(&self, app: &AppId) -> String {
        let installed = self.find(app).map(|found| found.name.clone());
        installed.unwrap_or_else(|| {
            let stem = program_of(app).and_then(Path::file_stem);
            stem.map_or_else(|| app.0.clone(), |stem| stem.to_string_lossy().into_owned())
        })
    }

    fn find(&self, app: &AppId) -> Option<&App> {
        self.apps
            .iter()
            .find(|installed| installed.id.0.eq_ignore_ascii_case(&app.0))
    }
}

/// What a window tells about its app.
struct Running<'a> {
    declared: Option<AppId>,
    program: Option<&'a Path>,
}

impl<'a> From<&'a WindowInfo> for Running<'a> {
    fn from(window: &'a WindowInfo) -> Self {
        Self {
            declared: window.app.as_ref().map(|app| AppId(app.0.clone())),
            program: window.program.as_deref(),
        }
    }
}

/// The program of an app that is named by its path.
pub fn program_of(app: &AppId) -> Option<&Path> {
    Some(Path::new(&app.0)).filter(|path| path.is_absolute())
}

fn is_same_file(first: &Path, second: &Path) -> bool {
    first.to_string_lossy().to_lowercase() == second.to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn running<'a>(declared: Option<&str>, program: &'a str) -> Running<'a> {
        Running {
            declared: declared.map(app),
            program: Some(Path::new(program)),
        }
    }

    fn catalogue() -> Catalogue {
        Catalogue {
            apps: vec![App {
                id: apps::AppId("Vendor.Editor".to_owned()),
                name: "Editor".to_owned(),
                program: Some(PathBuf::from(r"C:\Editor\editor.exe")),
            }],
        }
    }

    fn app(id: &str) -> AppId {
        AppId(id.to_owned())
    }

    #[test]
    fn an_app_is_recognised_by_its_name_or_its_program() {
        let catalogue = catalogue();
        let window = running(None, r"c:\editor\EDITOR.exe");
        assert!(catalogue.is_app_of(&app("Vendor.Editor"), &window));
        assert!(catalogue.is_app_of(&app(r"C:\Editor\editor.exe"), &window));
        assert!(!catalogue.is_app_of(&app(r"C:\Other\editor.exe"), &window));
        let renamed = running(Some("vendor.editor"), r"C:\launcher.exe");
        assert!(catalogue.is_app_of(&app("Vendor.Editor"), &renamed));
    }

    #[test]
    fn a_declared_name_counts_only_when_it_is_installed() {
        let catalogue = catalogue();
        let cases = [
            (Some("vendor.editor"), "vendor.editor"),
            (Some("Made.Up"), r"C:\x.exe"),
            (None, r"C:\x.exe"),
        ];
        for (declared, expected) in cases {
            let identity = catalogue.identity_of(&running(declared, r"C:\x.exe"));
            assert_eq!(identity, Some(app(expected)));
        }
    }

    #[test]
    fn a_program_is_known_to_windows_by_its_installed_name() {
        let ids = [r"c:\editor\Editor.exe", "vendor.editor", r"C:\x.exe"]
            .map(|id| catalogue().shell_id(&app(id)).0);
        assert_eq!(ids, ["Vendor.Editor", "Vendor.Editor", r"C:\x.exe"]);
    }

    #[test]
    fn an_app_is_shown_by_its_name() {
        let catalogue = catalogue();
        let names =
            ["Vendor.Editor", r"C:\Tools\paint.exe", "Gone.App"].map(|id| catalogue.name(&app(id)));
        assert_eq!(names, ["Editor", "paint", "Gone.App"]);
        assert!(!catalogue.is_installed(&app("Gone.App")));
    }
}
