//! Tests of the rules and of the places of the windows.

use super::*;
use crate::testing::TestResult;
use crate::tiling::Direction;

const AREA: Rect = Rect::new(100, 0, 1000, 800);
const EDITOR: &str = r"C:\Apps\Editor.exe";

fn app(name: &str) -> AppId {
    AppId(name.to_owned())
}

fn rule(name: &str, title: &str, effects: Effects) -> WindowRule {
    WindowRule {
        app: app(name),
        title: title.to_owned(),
        effects,
    }
}

fn shared(sharing: Sharing) -> Effects {
    Effects {
        tiling: Some(sharing),
        ..Effects::default()
    }
}

#[test]
fn a_rule_finds_its_app_by_path_or_by_name() {
    for name in [EDITOR, r"c:\apps\EDITOR.EXE", "editor.exe"] {
        let rules = [rule(name, "", shared(Sharing::Float))];
        let found = Effects::of(&rules, &app(EDITOR), "Any title");
        assert_eq!(found.tiling, Some(Sharing::Float), "{name}");
    }
    for name in ["ditor.exe", r"C:\Other\Editor.exe", ""] {
        let rules = [rule(name, "", shared(Sharing::Float))];
        assert_eq!(Effects::of(&rules, &app(EDITOR), ""), Effects::default());
    }
}

#[test]
fn every_word_of_the_title_must_be_there() {
    let rules = [rule(EDITOR, "Preferences  editor", shared(Sharing::Float))];
    let is_found = |title| Effects::of(&rules, &app(EDITOR), title).tiling.is_some();
    assert!(is_found("Editor – PREFERENCES"));
    assert!(!is_found("Preferences"));
}

#[test]
fn the_first_rule_wins_and_the_others_complete_it() {
    let see_through = Effects {
        opacity: Some(WindowOpacity::MIN),
        ..shared(Sharing::Tile)
    };
    let rules = [
        rule(EDITOR, "", shared(Sharing::Float)),
        rule(EDITOR, "", see_through),
    ];
    let found = Effects::of(&rules, &app(EDITOR), "");
    assert_eq!(found.tiling, Some(Sharing::Float));
    assert_eq!(found.opacity, Some(WindowOpacity::MIN));
}

#[test]
fn a_window_with_its_own_place_floats_unless_told_otherwise() {
    let centred = Effects {
        centre: Some(Switch::On),
        ..Effects::default()
    };
    assert_eq!(centred.sharing(), Some(Sharing::Float));
    let told = Effects {
        tiling: Some(Sharing::Tile),
        ..centred
    };
    assert_eq!(told.sharing(), Some(Sharing::Tile));
    let not_pinned = Effects {
        pin: Some(Switch::Off),
        ..Effects::default()
    };
    assert_eq!(not_pinned.sharing(), None);
}

#[test]
fn a_rule_gives_a_size_and_a_place() -> TestResult {
    let window = Rect::new(900, 700, 400, 300);
    assert_eq!(Effects::default().place(window, AREA), None);
    let sized = Effects {
        size: Some(RuleSize {
            width: 50.try_into()?,
            height: 25.try_into()?,
        }),
        ..Effects::default()
    };
    // Brought back into the area.
    assert_eq!(
        sized.place(window, AREA),
        Some(Rect::new(600, 600, 500, 200))
    );
    let other_screen = Effects {
        monitor: Some(MonitorId("2".to_owned())),
        ..Effects::default()
    };
    assert_eq!(
        other_screen.place(window, AREA),
        Some(Rect::new(400, 250, 400, 300))
    );
    Ok(())
}

#[test]
fn a_rule_is_read_as_the_user_writes_it() -> TestResult {
    let text = r#"{"app": "notepad.exe", "effects": {"tiling": "float", "desktop": 2, "pin": "on",
        "size": {"width": 60, "height": 70}, "opacity": 90}}"#;
    let read: WindowRule = serde_json::from_str(text)?;
    assert_eq!(read.effects.desktop.map(DesktopNumber::get), Some(2));
    assert_eq!(
        serde_json::from_str::<WindowRule>(&serde_json::to_string(&read)?)?,
        read
    );
    for wrong in [
        r#"{"app": "a", "effects": {"opacity": 5}}"#,
        r#"{"app": "a", "effects": {"colour": 5}}"#,
        r#"{"app": "a"}"#,
    ] {
        assert!(
            serde_json::from_str::<WindowRule>(wrong).is_err(),
            "{wrong}"
        );
    }
    Ok(())
}

#[test]
fn a_centred_window_never_leaves_the_area() {
    let small = Rect::new(0, 0, 200, 100);
    assert_eq!(centred(small, AREA), Rect::new(500, 350, 200, 100));
    assert_eq!(centred(Rect::new(0, 0, 5000, 5000), AREA), AREA);
}

#[test]
fn several_windows_make_a_cascade_that_stays_on_the_screen() {
    let small = Rect::new(0, 0, 200, 100);
    assert_eq!(cascaded(small, AREA, 0), centred(small, AREA));
    assert_eq!(cascaded(small, AREA, 1), Rect::new(540, 390, 200, 100));
    assert_eq!(cascaded(small, AREA, 1000), Rect::new(900, 700, 200, 100));
}

#[test]
fn a_step_stops_at_the_edge() {
    let window = Rect::new(130, 0, 200, 100);
    let step = |direction| {
        stepped(
            window,
            Step {
                direction,
                length: 50,
            },
            AREA,
        )
    };
    assert_eq!(step(Direction::Left).x, 100);
    assert_eq!(step(Direction::Right).x, 180);
    assert_eq!(step(Direction::Up).y, 0);
    assert_eq!(step(Direction::Down).y, 50);
}

#[test]
fn the_opposite_corner_stays_in_place() {
    let window = Rect::new(100, 100, 400, 300);
    let least = (200, 150);
    let pull = |point, by| resized(window, nearest_corner(window, point), by, least);
    assert_eq!(pull((450, 380), (10, -20)), Rect::new(100, 100, 410, 280));
    assert_eq!(pull((110, 110), (10, -20)), Rect::new(110, 80, 390, 320));
    // Too small: the corner that is pulled stops.
    assert_eq!(pull((110, 380), (900, -900)), Rect::new(300, 100, 200, 150));
}
