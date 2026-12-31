//! Something that Start can open, and the ranking of what matches a query.

use std::{collections::BTreeMap, path::Path};

use ledge_core::{
    calculator::{Number, evaluate_query},
    search::{Category, SearchIndex, UseCount},
    text::{CharLimit, sanitize},
};
use ledge_win::{
    apps::App,
    files::{FileKind, FoundFile, SETTINGS_PAGES, SettingsPage},
};

use crate::features::PanelKind;

const MAX_NAME: CharLimit = CharLimit(120);

/// How often each target was opened, by its key.
pub type Uses = BTreeMap<String, u32>;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    App(App),
    Page(&'static SettingsPage),
    File(FoundFile),
    /// A panel of Ledge.
    Tool(PanelKind),
    Sum(Number),
}

impl Target {
    /// What names the target from one day to the next.
    pub fn key(&self) -> String {
        match self {
            Self::App(app) => app.id.0.to_lowercase(),
            Self::Page(page) => page.address.to_owned(),
            Self::File(file) => file.path.to_string_lossy().to_lowercase(),
            Self::Tool(panel) => format!("ledge:{}", panel.label()),
            Self::Sum(result) => result.to_plain(),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::App(app) => sanitize(&app.name, MAX_NAME),
            Self::Page(page) => page.name.to_owned(),
            Self::File(file) => {
                let name = file.path.file_name().unwrap_or(file.path.as_os_str());
                sanitize(&name.to_string_lossy(), MAX_NAME)
            }
            Self::Tool(panel) => panel.label().to_owned(),
            Self::Sum(result) => result.to_string(),
        }
    }

    /// Where it is, when the name does not tell.
    pub fn detail(&self) -> String {
        match self {
            Self::File(file) => {
                let folder = file.path.parent().unwrap_or_else(|| Path::new(""));
                sanitize(&folder.to_string_lossy(), MAX_NAME)
            }
            Self::Sum(_) => "Enter copies the result".to_owned(),
            Self::App(_) | Self::Page(_) | Self::Tool(_) => String::new(),
        }
    }

    pub const fn group(&self) -> &'static str {
        match self {
            Self::App(_) => "Apps",
            Self::Page(_) => "Settings",
            Self::File(FoundFile {
                kind: FileKind::Folder,
                ..
            }) => "Folders",
            Self::File(_) => "Files",
            Self::Tool(_) => "Ledge",
            Self::Sum(_) => "Result",
        }
    }

    const fn category(&self) -> Category {
        match self {
            Self::App(_) | Self::Tool(_) | Self::Sum(_) => Category::App,
            Self::Page(_) => Category::Setting,
            Self::File(_) => Category::File,
        }
    }
}

/// Names ready to be searched, with what they open.
#[derive(Default)]
pub struct Catalogue {
    targets: Vec<Target>,
    index: SearchIndex,
}

impl Catalogue {
    /// Everything known without a search on the disk.
    pub fn new(apps: &[App], tools: &[PanelKind], uses: &Uses) -> Self {
        let targets = apps
            .iter()
            .cloned()
            .map(Target::App)
            .chain(tools.iter().copied().map(Target::Tool))
            .chain(SETTINGS_PAGES.iter().map(Target::Page));
        Self::of(targets, uses)
    }

    fn of(targets: impl Iterator<Item = Target>, uses: &Uses) -> Self {
        let mut catalogue = Self::default();
        for target in targets {
            let count = uses.get(&target.key()).copied().unwrap_or(0);
            catalogue
                .index
                .push(&target.name(), target.category(), UseCount(count));
            catalogue.targets.push(target);
        }
        catalogue
    }

    fn matches(&self, query: &str, limit: usize) -> Vec<Target> {
        self.index
            .search(query, limit)
            .into_iter()
            .filter_map(|id| self.targets.get(id.0).cloned())
            .collect()
    }

    /// The best targets for a query, best first, together with the files already found for it.
    pub fn search(
        &self,
        query: &str,
        files: &[FoundFile],
        uses: &Uses,
        limit: usize,
    ) -> Vec<Target> {
        let files = files.iter().cloned().map(Target::File);
        let known = self.matches(query, limit);
        let together = Self::of(known.into_iter().chain(files.clone()), uses);
        let sum = evaluate_query(query).map(Target::Sum);
        let mut found: Vec<Target> = sum
            .into_iter()
            .chain(together.matches(query, limit))
            .collect();
        // Windows finds words that the ranking does not see: such files come last.
        for file in files {
            if !found.contains(&file) {
                found.push(file);
            }
        }
        found.truncate(limit);
        found
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ledge_win::apps::AppId;

    use super::*;

    fn app(name: &str) -> App {
        App {
            id: AppId(format!("{name}.exe")),
            name: name.to_owned(),
            program: None,
        }
    }

    fn file(path: &str) -> FoundFile {
        FoundFile {
            path: PathBuf::from(path),
            kind: FileKind::File,
        }
    }

    fn names(catalogue: &Catalogue, query: &str, files: &[FoundFile], uses: &Uses) -> Vec<String> {
        let found = catalogue.search(query, files, uses, 3);
        found.iter().map(Target::name).collect()
    }

    #[test]
    fn apps_come_first_and_every_file_is_kept() {
        let uses = Uses::new();
        let catalogue = Catalogue::new(&[app("Photos"), app("Paint")], &[], &uses);
        let files = [file(r"C:\a\photo.png"), file(r"C:\a\x_photo_y.png")];
        assert_eq!(
            names(&catalogue, "photo", &files, &uses),
            ["Photos", "photo.png", "x_photo_y.png"]
        );
    }

    #[test]
    fn a_sum_is_the_best_hit() {
        let uses = Uses::new();
        let catalogue = Catalogue::new(&[app("2048")], &[PanelKind::Notes], &uses);
        assert_eq!(
            names(&catalogue, "2+3", &[], &uses)
                .first()
                .map(String::as_str),
            Some("5")
        );
        assert_eq!(names(&catalogue, "notes", &[], &uses)[0], "Notes");
    }

    #[test]
    fn habits_change_the_order_of_neighbours() {
        let apps = [app("Paint"), app("Pages")];
        let uses = Uses::from([("pages.exe".to_owned(), 60)]);
        let catalogue = Catalogue::new(&apps, &[], &uses);
        assert_eq!(names(&catalogue, "pa", &[], &uses)[0], "Pages");
    }
}
