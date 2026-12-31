//! The settings of the user, loaded field by field so that one mistake does not lose the others.

mod bar;
mod feature;
mod look;
mod opacity;
mod quick;
mod reader;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

pub use bar::{BarModules, Edge, Module};
pub use feature::{AltTabStyle, ClipboardSync, Feature, SessionRestore};
pub use look::{Look, Panel};
pub use opacity::{InvalidOpacity, Opacity};
pub use quick::QuickTile;
pub use reader::Warning;

use crate::identity::{AppId, MonitorId, TrayIconId};
use crate::shortcuts::{Action, Shortcut, Shortcuts};
use crate::store::{StoreError, back_up, read_text, save_json};
use crate::switch::Switch;
use crate::tiling::{Gap, Gaps, Layout};
use crate::window_rules::{Dimming, Effects, Sharing, WindowOpacity, WindowRule};
use reader::Reader;

/// The tools of a new bar.
const START_TOOLS: [Panel; 7] = [
    Panel::Notes,
    Panel::Calendar,
    Panel::YourDay,
    Panel::Timer,
    Panel::Calculator,
    Panel::Mail,
    Panel::Settings,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub edge: Edge,
    /// The parts of the bar, from left to right.
    pub modules: BarModules,
    features: BTreeMap<Feature, Switch>,
    pub look: Look,
    pub alt_tab: AltTabStyle,
    pub shortcuts: Shortcuts,
    /// In the order of the bar.
    pub pinned_apps: Vec<AppId>,
    /// The panels that the bar offers in its tools, from left to right.
    pub tools: Vec<Panel>,
    /// The small tiles of the quick settings, in their order.
    pub quick_tiles: Vec<QuickTile>,
    /// The icons of other programs that the bar shows. `None` until the user chooses: the first ones.
    pub pinned_tray_icons: Option<Vec<TrayIconId>>,
    pub session_restore: SessionRestore,
    /// Between the windows that share a screen, and around them.
    pub tiling_gaps: Gaps,
    /// The layout that the user chose for a screen.
    pub layouts: BTreeMap<MonitorId, Layout>,
    /// The screens whose windows the user put back: they are arranged only on request.
    pub manual_screens: Vec<MonitorId>,
    /// The apps whose windows never share a screen.
    pub never_tiled: Vec<AppId>,
    /// The first rule wins where two disagree.
    pub window_rules: Vec<WindowRule>,
    /// Of the windows that are not in use.
    pub inactive_opacity: WindowOpacity,
    /// Around the active window.
    pub dimming: Dimming,
    pub clipboard_sync: ClipboardSync,
    pub start_with_windows: Switch,
    /// Notifications are kept but not shown.
    pub do_not_disturb: Switch,
    /// The banners of Windows are held while Ledge shows its own.
    pub hold_windows_banners: Switch,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            edge: Edge::default(),
            modules: BarModules::usual(),
            features: BTreeMap::new(),
            look: Look::default(),
            alt_tab: AltTabStyle::default(),
            shortcuts: Shortcuts::default(),
            pinned_apps: Vec::new(),
            tools: START_TOOLS.to_vec(),
            quick_tiles: QuickTile::ALL.to_vec(),
            pinned_tray_icons: None,
            session_restore: SessionRestore::default(),
            tiling_gaps: Gaps::default(),
            layouts: BTreeMap::new(),
            manual_screens: Vec::new(),
            never_tiled: Vec::new(),
            window_rules: Vec::new(),
            inactive_opacity: WindowOpacity::MAX,
            dimming: Dimming::MIN,
            clipboard_sync: ClipboardSync::default(),
            start_with_windows: Switch::Off,
            do_not_disturb: Switch::Off,
            hold_windows_banners: Switch::Off,
        }
    }
}

/// The settings of a file, with the parts of it that were not used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    pub warnings: Vec<Warning>,
}

impl Settings {
    #[must_use]
    pub fn feature(&self, feature: Feature) -> Switch {
        self.features
            .get(&feature)
            .copied()
            .unwrap_or_else(|| feature.default_switch())
    }

    #[must_use]
    pub fn is_never_tiled(&self, app: &AppId) -> bool {
        self.never_tiled.iter().any(|other| other.is_same_app(app))
    }

    /// The rule for every window of an app, empty when there is none.
    #[must_use]
    pub fn rule_of(&self, app: &AppId) -> Effects {
        let known = self.window_rules.iter().find(|rule| is_whole(rule, app));
        known.map_or_else(Effects::default, |rule| rule.effects.clone())
    }

    /// Replaces the rule for every window of an app. An empty one goes away.
    pub fn set_rule(&mut self, app: &AppId, effects: Effects) {
        let known = self
            .window_rules
            .iter()
            .position(|rule| is_whole(rule, app));
        match known {
            Some(index) if effects == Effects::default() => {
                self.window_rules.remove(index);
            }
            Some(index) => self.window_rules[index].effects = effects,
            None if effects == Effects::default() => {}
            None => self.window_rules.push(WindowRule {
                app: app.clone(),
                title: String::new(),
                effects,
            }),
        }
    }

    /// Whether the user decided that a window floats or shares the screen. `None` when it is as for any other one.
    #[must_use]
    pub fn sharing(&self, app: &AppId, title: &str) -> Option<Sharing> {
        let by_rule = Effects::of(&self.window_rules, app, title).sharing();
        by_rule.or_else(|| self.is_never_tiled(app).then_some(Sharing::Float))
    }

    pub fn toggle_tiled(&mut self, app: &AppId) {
        if self.is_never_tiled(app) {
            self.never_tiled.retain(|other| !other.is_same_app(app));
        } else {
            self.never_tiled.push(app.clone());
        }
    }

    pub fn set_feature(&mut self, feature: Feature, switch: Switch) {
        self.features.insert(feature, switch);
    }

    /// Loads the settings; a missing file gives the defaults. When something in the file cannot be used, the file is
    /// first copied to `name.backup-N`, so that a later save loses nothing.
    ///
    /// # Errors
    /// `StoreError` when the file cannot be read or copied. The caller can go on with the defaults but must not save.
    pub fn load(path: &Path) -> Result<Loaded, StoreError> {
        let Some(text) = read_text(path)? else {
            return Ok(Loaded::default());
        };
        let loaded = Self::from_json(&text);
        if !loaded.warnings.is_empty() {
            back_up(path)?;
        }
        Ok(loaded)
    }

    /// # Errors
    /// `StoreError` when the file cannot be written; the previous one is then intact.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        save_json(path, self)
    }

    fn from_json(text: &str) -> Loaded {
        let mut settings = Self::default();
        let mut reader = Reader::new(text);
        reader.value("edge", &mut settings.edge);
        settings.modules.read(&mut reader, "modules");
        reader.map("features", &mut settings.features);
        reader.section("look", |look| settings.look.read(look));
        reader.value("alt_tab", &mut settings.alt_tab);
        let mut shortcuts: BTreeMap<Action, Option<Shortcut>> = BTreeMap::new();
        reader.map("shortcuts", &mut shortcuts);
        for (action, shortcut) in shortcuts {
            settings.shortcuts.set(action, shortcut);
        }
        reader.list("pinned_apps", &mut settings.pinned_apps);
        reader.list("tools", &mut settings.tools);
        reader.list("quick_tiles", &mut settings.quick_tiles);
        reader.value("pinned_tray_icons", &mut settings.pinned_tray_icons);
        reader.value("session_restore", &mut settings.session_restore);
        read_gaps(&mut reader, &mut settings.tiling_gaps);
        reader.map("layouts", &mut settings.layouts);
        reader.list("manual_screens", &mut settings.manual_screens);
        reader.list("never_tiled", &mut settings.never_tiled);
        reader.list("window_rules", &mut settings.window_rules);
        reader.value("inactive_opacity", &mut settings.inactive_opacity);
        reader.value("dimming", &mut settings.dimming);
        reader.value("clipboard_sync", &mut settings.clipboard_sync);
        reader.value("start_with_windows", &mut settings.start_with_windows);
        reader.value("do_not_disturb", &mut settings.do_not_disturb);
        reader.value("hold_windows_banners", &mut settings.hold_windows_banners);
        Loaded {
            settings,
            warnings: reader.finish(),
        }
    }
}

/// True for the rule of an app that does not look at the title.
fn is_whole(rule: &WindowRule, app: &AppId) -> bool {
    rule.title.is_empty() && rule.app.is_same_app(app)
}

/// Older files have one gap for both.
fn read_gaps(reader: &mut Reader, gaps: &mut Gaps) {
    let mut former: Option<Gap> = None;
    reader.value("tiling_gap", &mut former);
    if let Some(gap) = former {
        *gaps = Gaps::even(gap);
    }
    reader.section("tiling_gaps", |section| {
        section.value("inner", &mut gaps.inner);
        section.value("outer", &mut gaps.outer);
    });
}
