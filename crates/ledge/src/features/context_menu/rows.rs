//! The rows of a menu and their order.

use ledge_win::{
    apps::Icon,
    explorer::{
        Choice, EntryState, Layout, MenuEntry, MenuItem, Outcome, SortKey, SubmenuId, Target,
        ViewCommand,
    },
};

use super::label::Label;

const PASTE_VERB: &str = "paste";
const PASTE: char = '\u{E77F}';
const REFRESH: char = '\u{E72C}';
const VIEW: char = '\u{E8A9}';
const SORT: char = '\u{E8CB}';

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Entry(Entry),
    Separator,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub label: Label,
    pub picture: Picture,
    pub state: EntryState,
    pub act: Act,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    None,
    Glyph(char),
    /// For what cannot be undone.
    Danger(char),
    Icon(Icon),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Choose(Choice),
    /// Chosen before Windows gave its entries: it runs as soon as they arrive.
    ChooseLater(Verb),
    Open(Submenu),
    ShowOriginal,
    /// Windows has not answered yet.
    Wait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Submenu {
    Windows(SubmenuId),
    Layouts,
    SortKeys,
}

/// The commands that every file has, with a place of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Open,
    Cut,
    Copy,
    Rename,
    Delete,
}

impl Verb {
    /// The first group of the menu.
    const FIRST: [Self; 4] = [Self::Open, Self::Cut, Self::Copy, Self::Rename];

    /// The name that programs use.
    const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Rename => "rename",
            Self::Delete => "delete",
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::Open => "&Open",
            Self::Cut => "Cu&t",
            Self::Copy => "&Copy",
            Self::Rename => "Rena&me",
            Self::Delete => "&Delete",
        }
    }

    const fn picture(self) -> Picture {
        match self {
            Self::Open => Picture::Glyph('\u{E8E5}'),
            Self::Cut => Picture::Glyph('\u{E8C6}'),
            Self::Copy => Picture::Glyph('\u{E8C8}'),
            Self::Rename => Picture::Glyph('\u{E8AC}'),
            Self::Delete => Picture::Danger('\u{E74D}'),
        }
    }

    fn is(self, entry: &MenuEntry) -> bool {
        has_verb(entry, self.name())
    }

    fn row(self, entry: MenuEntry) -> Row {
        let mut entry = Entry::from(entry);
        entry.picture = self.picture();
        // Only the folder itself can open the box that renames a file.
        if self == Self::Rename {
            entry.act = Act::Choose(Choice::View(ViewCommand::Rename));
        }
        Row::Entry(entry)
    }
}

impl From<MenuEntry> for Entry {
    fn from(entry: MenuEntry) -> Self {
        Self {
            label: Label::parse(&entry.text),
            picture: entry.icon.map_or(Picture::None, Picture::Icon),
            state: entry.state,
            act: match entry.outcome {
                Outcome::Run(command) => Act::Choose(Choice::Command(command)),
                Outcome::Open(submenu) => Act::Open(Submenu::Windows(submenu)),
            },
        }
    }
}

/// What the choice becomes once Windows has given its entries.
pub fn choice_for(verb: Verb, items: &[MenuItem]) -> Option<Choice> {
    if verb == Verb::Rename {
        return Some(Choice::View(ViewCommand::Rename));
    }
    items.iter().find_map(|item| match item {
        MenuItem::Entry(entry) if verb.is(entry) => match entry.outcome {
            Outcome::Run(command) => Some(Choice::Command(command)),
            Outcome::Open(_) => None,
        },
        _ => None,
    })
}

/// The rows shown while Windows is slow. They keep their place when the others arrive.
pub fn first_rows(target: Target, can_paste: bool) -> Vec<Row> {
    let mut rows = match target {
        Target::Files => Verb::FIRST
            .into_iter()
            .map(|verb| own_row(verb.text(), verb.picture(), Act::ChooseLater(verb)))
            .collect(),
        Target::Folder => folder_rows(can_paste),
    };
    rows.push(Row::Separator);
    rows.push(Row::Entry(Entry {
        state: EntryState::Disabled,
        ..own_entry("Waiting for Windows", Picture::None, Act::Wait)
    }));
    rows
}

/// Every entry of Windows, with the usual ones first and Delete last.
pub fn arrange(target: Target, mut items: Vec<MenuItem>, can_paste: bool) -> Vec<Row> {
    let mut rows = match target {
        Target::Files => Verb::FIRST
            .into_iter()
            .map(|verb| take_verb(&mut items, verb).unwrap_or_else(|| missing_row(verb)))
            .collect(),
        Target::Folder => {
            items.retain(
                |item| !matches!(item, MenuItem::Entry(entry) if has_verb(entry, PASTE_VERB)),
            );
            folder_rows(can_paste)
        }
    };
    let delete = take_verb(&mut items, Verb::Delete);
    rows.push(Row::Separator);
    rows.extend(plain(items));
    rows.push(Row::Separator);
    rows.push(own_row(
        "Show the Windows menu",
        Picture::None,
        Act::ShowOriginal,
    ));
    rows.extend(delete);
    tidy(rows)
}

pub fn submenu_rows(items: Vec<MenuItem>) -> Vec<Row> {
    tidy(plain(items).collect())
}

pub fn layout_rows() -> Vec<Row> {
    [
        ("&Large icons", Layout::LargeIcons),
        ("&Medium icons", Layout::MediumIcons),
        ("&Small icons", Layout::SmallIcons),
        ("L&ist", Layout::List),
        ("&Details", Layout::Details),
        ("&Tiles", Layout::Tiles),
        ("&Content", Layout::Content),
    ]
    .map(|(text, layout)| view_row(text, Picture::None, ViewCommand::Show(layout)))
    .into()
}

pub fn sort_rows() -> Vec<Row> {
    [
        ("&Name", SortKey::Name),
        ("&Date modified", SortKey::DateModified),
        ("&Type", SortKey::Kind),
        ("&Size", SortKey::Size),
    ]
    .map(|(text, key)| view_row(text, Picture::None, ViewCommand::Sort(key)))
    .into()
}

/// What Explorer adds to the menu of a folder by itself: Windows does not give these entries.
fn folder_rows(can_paste: bool) -> Vec<Row> {
    let mut rows = vec![
        own_row("&View", Picture::Glyph(VIEW), Act::Open(Submenu::Layouts)),
        own_row(
            "S&ort by",
            Picture::Glyph(SORT),
            Act::Open(Submenu::SortKeys),
        ),
        view_row("R&efresh", Picture::Glyph(REFRESH), ViewCommand::Refresh),
    ];
    let mut paste = own_entry("&Paste", Picture::Glyph(PASTE), Act::Choose(Choice::Paste));
    if !can_paste {
        paste.state = EntryState::Disabled;
    }
    rows.push(Row::Entry(paste));
    rows
}

fn view_row(text: &str, picture: Picture, command: ViewCommand) -> Row {
    own_row(text, picture, Act::Choose(Choice::View(command)))
}

fn own_row(text: &str, picture: Picture, act: Act) -> Row {
    Row::Entry(own_entry(text, picture, act))
}

fn own_entry(text: &str, picture: Picture, act: Act) -> Entry {
    Entry {
        label: Label::parse(text),
        picture,
        state: EntryState::Enabled,
        act,
    }
}

fn has_verb(entry: &MenuEntry, name: &str) -> bool {
    entry
        .verb
        .as_deref()
        .is_some_and(|verb| verb.eq_ignore_ascii_case(name))
}

/// Takes the entry of a verb out.
fn take_verb(items: &mut Vec<MenuItem>, verb: Verb) -> Option<Row> {
    let index = items
        .iter()
        .position(|item| matches!(item, MenuItem::Entry(entry) if verb.is(entry)))?;
    match items.remove(index) {
        MenuItem::Entry(entry) => Some(verb.row(entry)),
        MenuItem::Separator => None,
    }
}

/// Holds the place of a usual command that these files do not have, so that the rows shown first
/// never move under the pointer.
fn missing_row(verb: Verb) -> Row {
    Row::Entry(Entry {
        state: EntryState::Disabled,
        ..own_entry(verb.text(), verb.picture(), Act::ChooseLater(verb))
    })
}

fn plain(items: Vec<MenuItem>) -> impl Iterator<Item = Row> {
    items.into_iter().map(|item| match item {
        MenuItem::Entry(entry) => Row::Entry(entry.into()),
        MenuItem::Separator => Row::Separator,
    })
}

/// Removes the separators that separate nothing.
fn tidy(mut rows: Vec<Row>) -> Vec<Row> {
    rows.dedup_by(|row, previous| *row == Row::Separator && *previous == Row::Separator);
    if rows.last() == Some(&Row::Separator) {
        rows.pop();
    }
    if rows.first() == Some(&Row::Separator) {
        rows.remove(0);
    }
    rows
}

#[cfg(test)]
mod tests;
