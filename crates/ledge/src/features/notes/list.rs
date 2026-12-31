//! What the left side of the notes shows: notes, notebooks or search results.

use jiff::{Timestamp, tz::TimeZone};
use ledge_core::{
    file_name::FileName,
    notes::{HitPlace, NoteId, NoteInfo},
};

use super::State;

use crate::hour::hour;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Note(NoteId),
    /// `None` for the notes of every notebook.
    Notebook(Option<FileName>),
}

/// Two lines of the list, and what a click opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub title: String,
    pub detail: String,
    pub entry: Entry,
}

pub fn notebooks(state: &State) -> Vec<ListRow> {
    let count = |count: usize| {
        if count == 1 {
            "1 note".to_owned()
        } else {
            format!("{count} notes")
        }
    };
    let total = state.library.iter().map(|book| book.notes.len()).sum();
    let all = ListRow {
        title: "All notes".to_owned(),
        detail: count(total),
        entry: Entry::Notebook(None),
    };
    let books = state.library.iter().map(|book| ListRow {
        title: book.name.to_string(),
        detail: count(book.notes.len()),
        entry: Entry::Notebook(Some(book.name.clone())),
    });
    std::iter::once(all).chain(books).collect()
}

/// The notes of a notebook, or of all of them, last changed first.
pub fn notes(state: &State, notebook: Option<&FileName>) -> Vec<ListRow> {
    let mut found: Vec<&NoteInfo> = state
        .library
        .iter()
        .filter(|book| notebook.is_none_or(|wanted| *wanted == book.name))
        .flat_map(|book| &book.notes)
        .collect();
    found.sort_by_key(|note| std::cmp::Reverse(note.modified));
    found
        .into_iter()
        .map(|note| ListRow {
            title: note.id.name.to_string(),
            detail: match notebook {
                Some(_) => day_of(note),
                None => format!("{}, {}", note.id.notebook, day_of(note)),
            },
            entry: Entry::Note(note.id.clone()),
        })
        .collect()
}

pub fn hits(state: &State) -> Vec<ListRow> {
    state
        .hits
        .iter()
        .map(|hit| ListRow {
            title: hit.id.name.to_string(),
            detail: match hit.place {
                HitPlace::Line(_) => hit.excerpt.clone(),
                HitPlace::Name => hit.id.notebook.to_string(),
            },
            entry: Entry::Note(hit.id.clone()),
        })
        .collect()
}

fn day_of(note: &NoteInfo) -> String {
    Timestamp::try_from(note.modified).map_or_else(
        |_| String::new(),
        |time| {
            let local = time.to_zoned_datetime(TimeZone::system());
            format!("{} {}", local.strftime("%-d %b"), hour(local.time()))
        },
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::features::notes::Notebook;

    fn book(name: &str, notes: &[(&str, u64)]) -> Notebook {
        let name = FileName::from_title(name);
        Notebook {
            notes: notes
                .iter()
                .map(|(title, seconds)| NoteInfo {
                    id: NoteId {
                        notebook: name.clone(),
                        name: FileName::from_title(title),
                    },
                    modified: SystemTime::UNIX_EPOCH + Duration::from_secs(*seconds),
                })
                .collect(),
            name,
        }
    }

    #[test]
    fn notes_of_every_notebook_are_in_one_order() {
        let state = State {
            library: vec![
                book("Home", &[("a", 1), ("b", 3)]),
                book("Work", &[("c", 2)]),
            ],
            ..State::default()
        };
        let titles =
            |rows: Vec<ListRow>| -> Vec<String> { rows.into_iter().map(|row| row.title).collect() };
        assert_eq!(titles(notes(&state, None)), ["b", "c", "a"]);
        assert_eq!(
            titles(notes(&state, Some(&FileName::from_title("Work")))),
            ["c"]
        );
        assert_eq!(titles(notebooks(&state)), ["All notes", "Home", "Work"]);
    }
}
