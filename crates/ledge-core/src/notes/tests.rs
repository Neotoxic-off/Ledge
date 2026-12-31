//! Tests of the notes, on real files in a temporary folder.

use super::*;
use crate::testing::{TempFolder, TestResult};

struct Fixture {
    store: NoteStore,
    work: FileName,
    /// Deleted when the test ends.
    _folder: TempFolder,
}

fn fixture() -> Result<Fixture, Box<dyn std::error::Error>> {
    let folder = TempFolder::new()?;
    let store = NoteStore::new(folder.path().join("notes"));
    let work = store.create_notebook("Work")?;
    Ok(Fixture {
        store,
        work,
        _folder: folder,
    })
}

#[test]
fn notes_are_created_saved_and_opened() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Plan")?;
    note.text = "# Hello".to_owned();
    assert!(note.is_modified());
    assert_eq!(store.save(&mut note)?, Saved::Written);
    assert_eq!(store.save(&mut note)?, Saved::Unchanged);
    assert_eq!(store.open(note.id())?, note);
    Ok(())
}

#[test]
fn notebooks_and_notes_are_listed() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let taken = store.create_notebook("Work");
    assert!(matches!(taken, Err(NoteError::Exists(_))));
    store.create(work, "Plan")?;
    let second = store.create(work, "Plan")?;
    assert_eq!(second.id().name.as_str(), "Plan 2");
    assert_eq!(store.notes(work)?.len(), 2);
    let home = store.create_notebook("home")?;
    assert_eq!(store.notes(&home)?, []);
    assert_eq!(store.notebooks()?, [home, work.clone()]);
    Ok(())
}

#[test]
fn save_makes_one_conflict_copy_when_the_file_changed_elsewhere() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Plan")?;
    let original = note.id().clone();
    fs::write(store.path(&original), "theirs")?;
    note.text = "mine".to_owned();
    let Saved::ConflictCopy(copy) = store.save(&mut note)? else {
        return Err("no conflict was found".into());
    };
    assert_eq!(copy.name.as_str(), "Plan (conflict)");
    assert_eq!(store.open(&original)?.text, "theirs");
    note.text = "mine again".to_owned();
    assert_eq!(store.save(&mut note)?, Saved::Written);
    assert_eq!(store.open(&copy)?.text, "mine again");
    Ok(())
}

#[test]
fn save_restores_a_deleted_file() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Plan")?;
    fs::remove_file(store.path(note.id()))?;
    note.text = "kept".to_owned();
    assert_eq!(store.save(&mut note)?, Saved::Written);
    assert_eq!(store.open(note.id())?.text, "kept");
    Ok(())
}

#[test]
fn save_refuses_to_replace_an_unreadable_file() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Plan")?;
    fs::write(store.path(note.id()), [0xFF])?;
    note.text = "new".to_owned();
    assert!(matches!(store.save(&mut note), Err(NoteError::Store(_))));
    assert!(note.is_modified());
    assert_eq!(fs::read(store.path(note.id()))?, [0xFF]);
    Ok(())
}

#[test]
fn rename_never_replaces_another_note() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Plan")?;
    store.create(work, "Other")?;
    let taken = store.rename(&mut note, "Other");
    assert!(matches!(taken, Err(NoteError::Exists(_))));
    store.rename(&mut note, "PLAN")?;
    store.rename(&mut note, "New: plan")?;
    assert_eq!(note.id().name.as_str(), "New- plan");
    Ok(())
}

#[test]
fn delete_keeps_every_note_in_the_trash() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let first = store.create(work, "Plan")?;
    let first_file = store.delete(first.id())?;
    assert!(matches!(
        store.delete(first.id()),
        Err(NoteError::Missing(_))
    ));
    assert!(matches!(store.open(first.id()), Err(NoteError::Missing(_))));
    let second = store.create(work, "Plan")?;
    assert_ne!(store.delete(second.id())?, first_file);
    assert!(first_file.exists());
    assert_eq!(store.notebooks()?, std::slice::from_ref(work));
    Ok(())
}

#[test]
fn search_finds_lines_and_names() -> TestResult {
    let Fixture { store, work, .. } = &fixture()?;
    let mut note = store.create(work, "Recipes")?;
    note.text = "Tarte\nCrème brûlée\ncreme".to_owned();
    store.save(&mut note)?;
    let hits = store.search("CREME", 10)?.hits;
    let places: Vec<HitPlace> = hits.iter().map(|hit| hit.place).collect();
    let line = |number| HitPlace::Line(LineNumber(number));
    assert_eq!(places, [line(1), line(2)]);
    assert_eq!(hits[0].excerpt, "Crème brûlée");
    assert_eq!(store.search("recip", 10)?.hits[0].place, HitPlace::Name);
    let counts = [store.search("creme", 1)?, store.search(" ", 10)?];
    assert_eq!(counts.map(|results| results.hits.len()), [1, 0]);
    Ok(())
}
