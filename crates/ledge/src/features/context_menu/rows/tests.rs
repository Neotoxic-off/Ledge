use ledge_win::explorer::CommandId;

use super::*;

fn item(text: &str, verb: Option<&str>, command: u32) -> MenuItem {
    MenuItem::Entry(MenuEntry {
        text: text.to_owned(),
        verb: verb.map(str::to_owned),
        icon: None,
        state: EntryState::Enabled,
        outcome: Outcome::Run(CommandId(command)),
    })
}

fn texts(rows: &[Row]) -> Vec<&str> {
    rows.iter()
        .map(|row| match row {
            Row::Entry(entry) => entry.label.text.as_str(),
            Row::Separator => "-",
        })
        .collect()
}

fn file_items() -> Vec<MenuItem> {
    vec![
        item("&Ouvrir", Some("open"), 1),
        MenuItem::Separator,
        item("Scan", None, 2),
        MenuItem::Separator,
        item("Co&uper", Some("Cut"), 3),
        item("Co&pier", Some("copy"), 4),
        MenuItem::Separator,
        item("Supprimer", Some("delete"), 5),
        item("Renommer", Some("rename"), 6),
        MenuItem::Separator,
        item("Propri\u{e9}t\u{e9}s", Some("properties"), 7),
    ]
}

#[test]
fn files_start_with_the_usual_commands_and_end_with_delete() {
    let rows = arrange(Target::Files, file_items(), true);
    let expected = [
        "Ouvrir",
        "Couper",
        "Copier",
        "Renommer",
        "-",
        "Scan",
        "-",
        "Propri\u{e9}t\u{e9}s",
        "-",
        "Show the Windows menu",
        "Supprimer",
    ];
    assert_eq!(texts(&rows), expected);
    assert!(matches!(
        rows.last(),
        Some(Row::Entry(Entry {
            picture: Picture::Danger(_),
            ..
        }))
    ));
}

#[test]
fn the_first_rows_keep_their_place_when_windows_answers() {
    let early = first_rows(Target::Files, false);
    let complete = arrange(Target::Files, file_items(), false);
    let places = |rows: &[Row]| rows.iter().take(4).map(picture_of).collect::<Vec<_>>();
    assert_eq!(places(&early), places(&complete));
}

fn picture_of(row: &Row) -> Option<Picture> {
    match row {
        Row::Entry(entry) => Some(entry.picture.clone()),
        Row::Separator => None,
    }
}

#[test]
fn a_folder_shows_paste_once() {
    let items = vec![
        item("Coller", Some("paste"), 1),
        item("Nouveau", Some("new"), 2),
    ];
    let rows = arrange(Target::Folder, items, true);
    let expected = [
        "View",
        "Sort by",
        "Refresh",
        "Paste",
        "-",
        "Nouveau",
        "-",
        "Show the Windows menu",
    ];
    assert_eq!(texts(&rows), expected);
}

#[test]
fn an_early_choice_finds_its_command() {
    let items = file_items();
    assert_eq!(
        choice_for(Verb::Copy, &items),
        Some(Choice::Command(CommandId(4)))
    );
    assert_eq!(
        choice_for(Verb::Rename, &[]),
        Some(Choice::View(ViewCommand::Rename))
    );
    assert_eq!(choice_for(Verb::Cut, &[]), None);
}

#[test]
fn a_missing_command_keeps_its_place() {
    let items = vec![item("Copier", Some("copy"), 1)];
    let rows = arrange(Target::Files, items, false);
    let states: Vec<_> = rows
        .iter()
        .take(4)
        .map(|row| match row {
            Row::Entry(entry) => Some(entry.state),
            Row::Separator => None,
        })
        .collect();
    let (off, on) = (Some(EntryState::Disabled), Some(EntryState::Enabled));
    assert_eq!(states, [off, off, on, off]);
}
