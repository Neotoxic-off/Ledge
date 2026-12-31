//! The apps of the PC, and the ranking of those that match a query.

use std::{collections::BTreeMap, ffi::OsStr};

use ledge_core::{
    search::{SearchIndex, UseCount},
    text::{CharLimit, fold, sanitize},
};
use ledge_win::apps::App;

/// What opens in another program than itself.
const DOCUMENTS: [&str; 8] = ["chm", "htm", "html", "md", "pdf", "rtf", "txt", "url"];
const MAX_NAME: CharLimit = CharLimit(120);

/// How often each app was opened, by its key.
pub type Uses = BTreeMap<String, u32>;

/// What names an app from one day to the next.
pub fn key_of(app: &App) -> String {
    app.id.0.to_lowercase()
}

pub fn name_of(app: &App) -> String {
    sanitize(&app.name, MAX_NAME)
}

/// Installers also put their manuals and web pages in the Start menu of Windows.
fn is_app(app: &App) -> bool {
    let Some(target) = &app.program else {
        return true;
    };
    let is_page = target
        .to_str()
        .is_some_and(|target| target.starts_with("http://") || target.starts_with("https://"));
    let extension = target.extension().and_then(OsStr::to_str);
    let is_document = extension.is_some_and(|extension| {
        DOCUMENTS
            .iter()
            .any(|document| extension.eq_ignore_ascii_case(document))
    });
    !is_page && !is_document
}

/// Two rows of the grid.
const MOST_USED: usize = 14;

/// The apps that the user opened here most often, the first one above.
pub fn most_used<'a>(apps: impl Iterator<Item = &'a App>, uses: &Uses) -> Vec<App> {
    let opened = |app: &App| uses.get(&key_of(app)).copied().unwrap_or(0);
    let mut chosen: Vec<&App> = apps.filter(|app| opened(app) > 0).collect();
    chosen.sort_by_key(|app| std::cmp::Reverse(opened(app)));
    chosen.truncate(MOST_USED);
    chosen.into_iter().cloned().collect()
}

/// Names ready to be searched, with their apps, in alphabetical order.
#[derive(Default)]
pub struct Catalogue {
    apps: Vec<App>,
    index: SearchIndex,
}

impl Catalogue {
    pub fn new(apps: &[App], uses: &Uses) -> Self {
        let mut apps: Vec<App> = apps.iter().filter(|app| is_app(app)).cloned().collect();
        apps.sort_by_cached_key(|app| fold(&app.name));
        let mut index = SearchIndex::default();
        for app in &apps {
            let count = uses.get(&key_of(app)).copied().unwrap_or(0);
            index.push(&name_of(app), UseCount(count));
        }
        Self { apps, index }
    }

    pub fn all(&self) -> &[App] {
        &self.apps
    }

    /// The best hit first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<App> {
        self.index
            .search(query, limit)
            .into_iter()
            .filter_map(|id| self.apps.get(id.0).cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::apps::AppId;

    use super::*;

    fn app(name: &str) -> App {
        App {
            id: AppId(format!("{name}.exe")),
            name: name.to_owned(),
            program: None,
        }
    }

    fn names(apps: &[App]) -> Vec<String> {
        apps.iter().map(name_of).collect()
    }

    #[test]
    fn only_the_apps_that_were_opened_are_at_hand() {
        let uses = Uses::from([("pages.exe".to_owned(), 60), ("paint.exe".to_owned(), 90)]);
        let apps = [app("Pages"), app("Notepad"), app("Paint")];
        assert_eq!(most_used(apps.iter(), &uses), [app("Paint"), app("Pages")]);
        assert_eq!(most_used(apps.iter(), &Uses::default()), []);
    }

    #[test]
    fn apps_are_in_alphabetical_order() {
        let catalogue = Catalogue::new(
            &[app("paint"), app("Notepad"), app("Édition")],
            &Uses::new(),
        );
        assert_eq!(names(catalogue.all()), ["Édition", "Notepad", "paint"]);
    }

    #[test]
    fn manuals_and_web_pages_are_not_apps() {
        let targets = [
            (r"C:\Tool\tool.exe", true),
            (r"C:\Windows\system32\services.msc", true),
            ("steam://rungameid/1", true),
            ("::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", true),
            (r"C:\Tool\Manual.PDF", false),
            (r"C:\Tool\help.chm", false),
            ("https://example.com/", false),
        ];
        for (target, is_kept) in targets {
            let entry = App {
                program: Some(target.into()),
                ..app("Tool")
            };
            let catalogue = Catalogue::new(&[entry], &Uses::new());
            assert_eq!(!catalogue.all().is_empty(), is_kept, "{target}");
        }
    }

    #[test]
    fn only_apps_that_match_are_found() {
        let catalogue = Catalogue::new(&[app("Photos"), app("Paint")], &Uses::new());
        assert_eq!(names(&catalogue.search("photo", 3)), ["Photos"]);
        assert_eq!(catalogue.search("2+3", 3), []);
    }

    #[test]
    fn habits_change_the_order_of_neighbours() {
        let uses = Uses::from([("pages.exe".to_owned(), 60)]);
        let catalogue = Catalogue::new(&[app("Paint"), app("Pages")], &uses);
        assert_eq!(names(&catalogue.search("pa", 3))[0], "Pages");
    }
}
