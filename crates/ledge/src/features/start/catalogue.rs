//! The apps of the PC, and the ranking of those that match a query.

use std::collections::BTreeMap;

use ledge_core::{
    search::{SearchIndex, UseCount},
    text::{CharLimit, fold, sanitize},
};
use ledge_win::apps::App;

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

/// Names ready to be searched, with their apps, in alphabetical order.
#[derive(Default)]
pub struct Catalogue {
    apps: Vec<App>,
    index: SearchIndex,
}

impl Catalogue {
    pub fn new(apps: &[App], uses: &Uses) -> Self {
        let mut apps = apps.to_vec();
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
    fn apps_are_in_alphabetical_order() {
        let catalogue = Catalogue::new(
            &[app("paint"), app("Notepad"), app("Édition")],
            &Uses::new(),
        );
        assert_eq!(names(catalogue.all()), ["Édition", "Notepad", "paint"]);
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
