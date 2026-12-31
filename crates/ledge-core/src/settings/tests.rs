//! Tests of the settings.

use std::fs;

use super::*;
use crate::accent::Accent;
use crate::spring::Motion;
use crate::style::Style;
use crate::testing::{TempFolder, TestResult};

const DAMAGED: &str = r#"{
    "edge": "left", "theme": "dark",
    "modules": ["clock", "weather", "clock", "apps"],
    "features": {"mail": "on", "notes": true, "cooking": "on"},
    "look": {"style": "hatch", "accent": 3, "panel_opacity": 10, "font": "x", "panel_styles": {"mail": "keybed"}},
    "shortcuts": {"mail": "Win+Alt+Z", "notes": "N", "start": null},
    "pinned_apps": "C:\\a.exe"
}"#;

const DAMAGED_FIELDS: &[&str] = &[
    "edge",
    "modules[1]",
    "modules[2]",
    "features.cooking",
    "features.notes",
    "look.accent",
    "look.panel_opacity",
    "look.font",
    "shortcuts.notes",
    "pinned_apps",
    "theme",
];

const GALLERY_STYLE: &str = r##"{"name": "Tide", "base": "enamel", "body": "#07141B", "text": "#F0F7FA",
    "text_secondary": "#B4C6CF", "body_radius": 18, "control_radius": 10}"##;

fn changed_look() -> Look {
    Look {
        style: Style::Beacon,
        gallery_style: serde_json::from_str(GALLERY_STYLE).ok(),
        panel_styles: BTreeMap::from([(Panel::Mail, Style::Ledger)]),
        accent: Accent::Moss,
        motion: Motion::Off,
        panel_opacity: Opacity::MIN,
        picture: Some("C:\\picture.png".into()),
    }
}

fn rule() -> WindowRule {
    WindowRule {
        app: AppId("editor.exe".into()),
        title: "preferences".into(),
        effects: Effects {
            centre: Some(Switch::On),
            ..Effects::default()
        },
    }
}

/// Every field differs from its default.
fn changed() -> Settings {
    let mut settings = Settings {
        edge: Edge::Top,
        look: changed_look(),
        alt_tab: AltTabStyle::Atlas,
        pinned_apps: vec![AppId("C:\\a.exe".into())],
        quick_tiles: vec![QuickTile::Cast, QuickTile::Dark],
        pinned_tray_icons: Some(vec![TrayIconId("chat.exe#1".into())]),
        session_restore: SessionRestore::Never,
        clipboard_sync: ClipboardSync::Automatic,
        start_with_windows: Switch::On,
        do_not_disturb: Switch::On,
        hold_windows_banners: Switch::On,
        window_rules: vec![rule()],
        inactive_opacity: WindowOpacity::MIN,
        dimming: Dimming::MAX,
        ..Settings::default()
    };
    settings.modules.move_to(Module::Clock, 0);
    settings.modules.set_switch(Module::Timer, Switch::Off);
    settings.set_feature(Feature::Lyrics, Switch::On);
    settings.set_feature(Feature::Tray, Switch::On);
    let shortcuts = &mut settings.shortcuts;
    shortcuts.set(Action::Mail, None);
    shortcuts.set(Action::Notes, Action::Mail.default_shortcut());
    settings
}

fn warned(loaded: &Loaded) -> Vec<&str> {
    let warnings = loaded.warnings.iter();
    warnings.map(|warning| warning.field.as_str()).collect()
}

#[test]
fn defaults_are_the_agreed_ones() {
    let settings = Settings::default();
    for feature in [
        Feature::Lyrics,
        Feature::Phone,
        Feature::Mail,
        Feature::Call,
        Feature::ContextMenu,
    ] {
        assert_eq!(settings.feature(feature), Switch::Off, "{feature:?}");
    }
    assert_eq!(settings.feature(Feature::Search), Switch::On);
    let choices = (settings.clipboard_sync, settings.alt_tab);
    assert_eq!(choices, (ClipboardSync::OnClick, AltTabStyle::Carousel));
    let expected = Look {
        style: Style::Glass,
        panel_styles: BTreeMap::new(),
        accent: Accent::Teal,
        motion: Motion::Bouncy,
        panel_opacity: Opacity::MIN,
        gallery_style: None,
        picture: None,
    };
    assert_eq!(settings.look, expected);
    let (usual, extra) = Module::ALL.split_at(15);
    assert_eq!(settings.modules.as_slice(), usual);
    let off = [
        Module::Graphics,
        Module::Disk,
        Module::Network,
        Module::ShowDesktop,
    ];
    assert_eq!(extra, off);
}

#[test]
fn a_file_from_before_the_extra_modules_keeps_its_bar() {
    let loaded = Settings::from_json(r#"{"modules": ["memory", "apps", "clock"]}"#);
    assert_eq!(loaded.warnings, []);
    let kept = [Module::Memory, Module::Apps, Module::Clock];
    assert_eq!(loaded.settings.modules.as_slice(), kept);
    let extra = Settings::from_json(r#"{"modules": ["apps", "show-desktop", "disk"]}"#);
    let expected = [Module::Apps, Module::ShowDesktop, Module::Disk];
    assert_eq!(extra.settings.modules.as_slice(), expected);
}

#[test]
fn save_then_load_gives_the_same_settings() -> TestResult {
    let folder = TempFolder::new()?;
    let path = folder.path().join("settings.json");
    assert_eq!(Settings::load(&path)?, Loaded::default());
    for settings in [Settings::default(), changed()] {
        settings.save(&path)?;
        let expected = Loaded {
            settings,
            warnings: Vec::new(),
        };
        assert_eq!(Settings::load(&path)?, expected);
    }
    Ok(())
}

#[test]
fn a_damaged_file_is_copied_and_left_alone() -> TestResult {
    let folder = TempFolder::new()?;
    let path = folder.path().join("settings.json");
    fs::write(&path, DAMAGED)?;
    assert_eq!(warned(&Settings::load(&path)?), DAMAGED_FIELDS);
    assert_eq!(fs::read_to_string(&path)?, DAMAGED);
    let copy = folder.path().join("settings.json.backup-1");
    assert_eq!(fs::read_to_string(copy)?, DAMAGED);
    Ok(())
}

#[test]
fn invalid_fields_fall_back_alone() {
    let settings = Settings::from_json(DAMAGED).settings;
    let defaults = Settings::default();
    assert_eq!(settings.edge, defaults.edge);
    assert_eq!(settings.look.accent, defaults.look.accent);
    assert_eq!(settings.feature(Feature::Notes), Switch::On);
}

#[test]
fn one_gap_becomes_two() {
    let read = |text: &str| Settings::from_json(text).settings.tiling_gaps;
    assert_eq!(read(r#"{"tiling_gap": 12}"#), Gaps::even(Gap(12)));
    let both = r#"{"tiling_gap": 12, "tiling_gaps": {"outer": 0}}"#;
    let expected = Gaps {
        inner: Gap(12),
        outer: Gap(0),
    };
    assert_eq!(read(both), expected);
    assert_eq!(Settings::from_json(both).warnings, []);
}

#[test]
fn a_bar_without_a_visible_module_falls_back() {
    let loaded = Settings::from_json(r#"{"modules": ["timer"]}"#);
    assert_eq!(warned(&loaded), ["modules"]);
    assert_eq!(loaded.settings.modules, Settings::default().modules);
}

#[test]
fn valid_fields_next_to_invalid_ones_are_kept() -> TestResult {
    let settings = Settings::from_json(DAMAGED).settings;
    let modules = settings.modules.as_slice();
    assert_eq!(modules, [Module::Clock, Module::Apps]);
    assert_eq!(settings.look.style, Style::Hatch);
    assert_eq!(settings.look.panel_style(Panel::Mail), Style::Keybed);
    assert_eq!(settings.feature(Feature::Mail), Switch::On);
    assert_eq!(settings.shortcuts.get(Action::Start), None);
    let mail = settings.shortcuts.get(Action::Mail);
    assert_eq!(mail, Some("Win+Alt+Z".parse()?));
    Ok(())
}

#[test]
fn a_broken_file_gives_defaults_and_a_warning() {
    for text in ["", "{", "[]", "null"] {
        let loaded = Settings::from_json(text);
        assert_eq!(loaded.settings, Settings::default(), "{text}");
        assert_eq!(warned(&loaded), [""], "{text}");
    }
    assert_eq!(Settings::from_json("\u{feff}{}").warnings, []);
}

#[test]
fn an_older_file_keeps_the_usual_quick_settings() {
    let loaded = Settings::from_json(r#"{"edge": "top"}"#);
    assert_eq!(loaded.warnings, []);
    assert_eq!(loaded.settings.quick_tiles, QuickTile::ALL);
    assert_eq!(loaded.settings.pinned_tray_icons, None);
    let none = Settings::from_json(r#"{"quick_tiles": [], "pinned_tray_icons": []}"#).settings;
    assert_eq!(none.quick_tiles, []);
    assert_eq!(none.pinned_tray_icons, Some(Vec::new()));
}

#[test]
fn an_unreadable_file_is_an_error() -> TestResult {
    let folder = TempFolder::new()?;
    let result = Settings::load(folder.path());
    assert!(matches!(result, Err(StoreError::Read { .. })));
    Ok(())
}

#[test]
fn a_rule_or_the_menu_of_an_app_keeps_its_windows_apart() {
    let editor = AppId("editor.exe".into());
    let mut settings = changed();
    let sharing = |from: &Settings, title| from.sharing(&editor, title);
    assert_eq!(sharing(&settings, "Preferences"), Some(Sharing::Float));
    assert_eq!(sharing(&settings, "Letter"), None);
    settings.toggle_tiled(&editor);
    assert_eq!(sharing(&settings, "Letter"), Some(Sharing::Float));
}

#[test]
fn the_rule_of_an_app_leaves_those_with_a_title() {
    let editor = AppId("editor.exe".into());
    let mut settings = changed();
    assert_eq!(settings.rule_of(&editor), Effects::default());
    let pinned = Effects {
        pin: Some(Switch::On),
        ..Effects::default()
    };
    settings.set_rule(&editor, pinned.clone());
    assert_eq!(settings.rule_of(&editor), pinned);
    assert_eq!(settings.window_rules.len(), 2);
    settings.set_rule(&editor, Effects::default());
    settings.set_rule(&editor, Effects::default());
    assert_eq!(settings.window_rules, [rule()]);
}
