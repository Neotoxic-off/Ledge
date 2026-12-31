//! Search in the text and the names of the notes.

use std::fs;

use super::{LineNumber, NoteError, NoteId, NoteStore};
use crate::text::{CharLimit, fold, sanitize};

const MAX_EXCERPT: CharLimit = CharLimit(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitPlace {
    Line(LineNumber),
    /// Only the name of the note matches.
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub id: NoteId,
    pub place: HitPlace,
    pub excerpt: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub hits: Vec<Hit>,
    /// Notes that could not be read.
    pub unreadable: Vec<NoteId>,
}

impl NoteStore {
    /// Lines and names that contain `query`, ignoring case and accents, up to `limit`.
    ///
    /// # Errors
    /// `NoteError::Store` when a folder cannot be read.
    pub fn search(&self, query: &str, limit: usize) -> Result<SearchResults, NoteError> {
        let folded = fold(query.trim());
        let mut results = SearchResults::default();
        if folded.is_empty() {
            return Ok(results);
        }
        for id in self.every_note()? {
            match fs::read(self.path(&id)) {
                Ok(content) => {
                    // Lossy, because a file in another encoding can still be searched.
                    let text = String::from_utf8_lossy(&content);
                    results.hits.extend(hits(&id, &text, &folded));
                }
                Err(_) => results.unreadable.push(id),
            }
            if results.hits.len() >= limit {
                results.hits.truncate(limit);
                break;
            }
        }
        Ok(results)
    }

    fn every_note(&self) -> Result<Vec<NoteId>, NoteError> {
        let mut ids = Vec::new();
        for notebook in self.notebooks()? {
            ids.extend(self.notes(&notebook)?.into_iter().map(|note| note.id));
        }
        Ok(ids)
    }
}

/// The lines of a note that match, or its name when no line does.
fn hits(id: &NoteId, text: &str, query: &str) -> Vec<Hit> {
    let hit = |place, line: &str| Hit {
        id: id.clone(),
        place,
        excerpt: sanitize(line, MAX_EXCERPT),
    };
    let mut found: Vec<Hit> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| fold(line).contains(query))
        .map(|(number, line)| hit(HitPlace::Line(LineNumber(number)), line))
        .collect();
    if found.is_empty() && fold(id.name.as_str()).contains(query) {
        found.push(hit(HitPlace::Name, text.lines().next().unwrap_or_default()));
    }
    found
}
