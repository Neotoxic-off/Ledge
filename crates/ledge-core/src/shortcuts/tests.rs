//! Tests of the shortcuts.

use super::*;
use crate::testing::TestResult;

#[test]
fn shortcuts_are_parsed_and_shown() -> TestResult {
    let cases = [
        ("Win+Alt+M", "Win+Alt+M"),
        (" alt + WINDOWS + m ", "Win+Alt+M"),
        ("shift+control+pageup", "Ctrl+Shift+PageUp"),
        ("F1", "F1"),
        ("shift+f24", "Shift+F24"),
        ("Ctrl+Alt+Left", "Ctrl+Alt+Left"),
        ("Win+Alt+0", "Win+Alt+0"),
    ];
    for (text, shown) in cases {
        let shortcut: Shortcut = text.parse()?;
        assert_eq!(shortcut.to_string(), shown);
        assert_eq!(shown.parse::<Shortcut>()?, shortcut);
    }
    Ok(())
}

#[test]
fn keys_and_modifiers_have_their_windows_codes() -> TestResult {
    let shortcut: Shortcut = "Win+Alt+F2".parse()?;
    assert_eq!(shortcut.modifiers().bits(), 0b1001);
    assert_eq!(shortcut.key().virtual_key(), 0x71);
    assert_eq!(Key::from_virtual_key(0x71), Some(shortcut.key()));
    assert_eq!(Key::from_virtual_key(0xFF), None);
    Ok(())
}

#[test]
fn invalid_shortcuts_are_explained() {
    let unknown = |name: &str| ShortcutError::UnknownKey(name.into());
    let cases = [
        ("", ShortcutError::NoKey),
        ("Win+Alt", ShortcutError::NoKey),
        ("Win+", ShortcutError::NoKey),
        ("Win+A+B", ShortcutError::SeveralKeys),
        ("Win+Banana", unknown("Banana")),
        ("Win+F25", unknown("F25")),
        ("Win+é", unknown("é")),
        ("A", ShortcutError::NoModifier),
        ("Shift+A", ShortcutError::NoModifier),
    ];
    for (text, expected) in cases {
        assert_eq!(text.parse::<Shortcut>(), Err(expected), "{text}");
    }
}

#[test]
fn every_action_has_a_valid_default_of_its_own() {
    let shortcuts = Shortcuts::default();
    assert!(shortcuts.duplicates().is_empty());
    assert_eq!(shortcuts.assigned().count(), Action::ALL.len());
    for (action, shortcut) in shortcuts.assigned() {
        assert_eq!(shortcut.to_string().parse(), Ok(shortcut), "{action:?}");
    }
}

#[test]
fn space_actions_have_the_number_of_their_label() {
    for action in Action::ALL {
        let number = action.space_number().map(|n| u8::from(n).to_string());
        let in_label = action.label().strip_prefix("Space ");
        assert_eq!(number.as_deref(), in_label);
    }
}

#[test]
fn changes_are_kept_and_duplicates_found() {
    let mut shortcuts = Shortcuts::default();
    let mail = Action::Mail.default_shortcut();
    shortcuts.set(Action::Notes, mail);
    let shared: Vec<Vec<Action>> = shortcuts.duplicates().into_values().collect();
    assert_eq!(shared, [[Action::Mail, Action::Notes]]);
    shortcuts.set(Action::Mail, None);
    assert_eq!(shortcuts.get(Action::Mail), None);
    assert!(shortcuts.duplicates().is_empty());
    shortcuts.set(Action::Mail, mail);
    shortcuts.set(Action::Notes, Action::Notes.default_shortcut());
    assert_eq!(shortcuts, Shortcuts::default());
}
