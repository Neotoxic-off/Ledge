use ledge_win::automation::FieldText;

use super::*;

const fn plain(key: Key) -> KeyPress {
    KeyPress {
        key,
        has_control: false,
        has_shift: false,
        has_alt: false,
    }
}

const fn shift(key: Key) -> KeyPress {
    KeyPress {
        has_shift: true,
        ..plain(key)
    }
}

const fn control(key: Key) -> KeyPress {
    KeyPress {
        has_control: true,
        ..plain(key)
    }
}

fn press(field: &mut TextField, presses: &[KeyPress]) {
    for press in presses {
        field.apply(Gesture::Edit(*press));
    }
}

fn write(field: &mut TextField, text: &str) {
    for character in text.chars() {
        field.apply(Gesture::Type(character));
    }
}

#[test]
fn typing_and_deleting_follow_the_caret() {
    let mut field = TextField::new("né");
    press(&mut field, &[plain(Key::Left)]);
    write(&mut field, "o");
    assert_eq!((field.text(), field.caret()), ("noé", 2));
    press(
        &mut field,
        &[
            plain(Key::Delete),
            plain(Key::Delete),
            plain(Key::Backspace),
        ],
    );
    assert_eq!(field.text(), "n");
    press(&mut field, &[plain(Key::Home), plain(Key::Backspace)]);
    assert_eq!(field.text(), "n");
}

#[test]
fn caret_never_falls_inside_a_character() {
    let mut field = TextField::new("é!");
    field.put_caret(1, Reach::Move);
    assert_eq!(field.caret(), 0);
    field.put_caret(99, Reach::Move);
    assert_eq!(field.caret(), 3);
}

#[test]
fn typing_replaces_the_selection() {
    let mut field = TextField::new("one two");
    press(
        &mut field,
        &[KeyPress {
            has_control: true,
            ..shift(Key::Left)
        }],
    );
    assert_eq!(field.selection(), 4..7);
    write(&mut field, "2");
    assert_eq!(field.text(), "one 2");
    press(&mut field, &[control(Key::Character('A'))]);
    press(&mut field, &[plain(Key::Left)]);
    assert_eq!((field.selection(), field.caret()), (0..0, 0));
}

#[test]
fn undo_goes_back_word_by_word() {
    let undo = control(Key::Character('Z'));
    let mut field = TextField::default();
    write(&mut field, "one two");
    press(&mut field, &[control(Key::Backspace)]);
    assert_eq!(field.text(), "one ");
    let mut steps = Vec::new();
    for _ in 0..4 {
        press(&mut field, &[undo]);
        steps.push(field.text().to_owned());
    }
    assert_eq!(steps, ["one two", "one", "", ""]);
}

#[test]
fn lines_belong_to_editors_only() {
    let mut line = TextField::new("a");
    assert!(!line.apply(Gesture::Edit(plain(Key::Enter))));
    assert!(!line.apply(Gesture::Edit(plain(Key::Down))));
    let mut editor = TextField::paragraphs("ab\ncd");
    press(&mut editor, &[plain(Key::Down)]);
    assert_eq!(editor.take_targets(), [(Target::Lines(1.0), Reach::Move)]);
    editor.put_caret(4, Reach::Move);
    press(&mut editor, &[plain(Key::Home), plain(Key::Enter)]);
    assert_eq!((editor.text(), editor.caret()), ("ab\n\ncd", 4));
    press(&mut editor, &[shift(Key::End)]);
    assert_eq!(editor.selection(), 4..6);
}

#[test]
fn pasted_text_is_made_safe_for_the_field() {
    let text = "a\r\nb\tc\u{7}";
    assert_eq!(pasted(text, Shape::Line), "a b c");
    assert_eq!(pasted(text, Shape::Paragraphs), "a\nb c");
}

#[test]
fn a_long_line_scrolls_only_as_needed() {
    let mut field = TextField::default();
    assert_eq!(field.scroll_line(50.0, 100.0), 0.0);
    assert_eq!(field.scroll_line(150.0, 100.0), 50.0);
    assert_eq!(field.scroll_line(60.0, 100.0), 50.0);
    assert_eq!(field.scroll_line(10.0, 100.0), 10.0);
}

#[test]
fn a_masked_field_shows_one_bullet_per_character_and_keeps_no_history() {
    let mut field = TextField::masked();
    field.insert("h\u{e9}llo");
    assert_eq!(field.shown(), "\u{2022}".repeat(5));
    assert_eq!((field.to_shown(3), field.position_of(6)), (6, 3));
    assert_eq!(field.position_of(99), field.text().len());
    field.undo();
    assert_eq!(field.text(), "h\u{e9}llo");
    field.clear();
    assert_eq!(field, TextField::masked());
}

#[test]
fn a_line_has_a_limit() {
    let mut field = TextField::default();
    field.insert(&"a".repeat(3 * MAX_LINE));
    field.insert("b");
    assert_eq!(field.text(), "a".repeat(MAX_LINE));
}

#[test]
fn a_screen_reader_gets_the_text_of_a_visible_field_only() {
    let mut masked = TextField::masked();
    masked.insert("secret");
    assert_eq!(masked.spoken(), FieldText::Masked);
    let line = TextField::new("Ada").spoken();
    assert_eq!(line, FieldText::Line("Ada".to_owned()));
}
