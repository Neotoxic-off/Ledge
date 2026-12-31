//! The menu of an app of the bar.

use std::{path::PathBuf, rc::Rc};

use ledge_core::{
    identity::MonitorId,
    switch::Switch,
    text::{CharLimit, sanitize},
    window_rules::RulePart,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Apps, close_all, worker::file_name};
use crate::{
    desktop::BarApp,
    features::placement::displays,
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const WIDTH: f32 = 280.0;
const PADDING: f32 = 12.0;
const ROW: f32 = 32.0;
const GAP: f32 = 4.0;
const GLYPH: f32 = 32.0;
const NAME_LIMIT: CharLimit = CharLimit(80);
const FILE_ICON: char = '\u{E8A5}';
const NEW_ICON: char = '\u{E710}';
const PIN_ICON: char = '\u{E718}';
const UNPIN_ICON: char = '\u{E77A}';
const TILES_ICON: char = '\u{ECA5}';
const CLOSE_ICON: char = '\u{E711}';
const MORE_ICON: char = '\u{E70D}';
const LESS_ICON: char = '\u{E70E}';
const VALUE_INSET: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// The position of a recent file.
    OpenRecent(usize),
    NewWindow,
    TogglePin,
    ToggleTiled,
    /// Shows the parts of the rule for the windows of the app, or hides them.
    ToggleRule,
    StepRule(RulePart),
    CloseAll,
}

struct Item {
    action: MenuAction,
    icon: char,
    name: String,
    /// What a part of the rule says now.
    value: String,
}

impl Item {
    fn spoken(&self) -> String {
        if self.value.is_empty() {
            return self.name.clone();
        }
        format!("{}: {}", self.name, self.value)
    }
}

pub struct AppMenuView {
    apps: Rc<Apps>,
    app: BarApp,
    recent: Vec<PathBuf>,
    rule: Rule,
    monitors: Vec<MonitorId>,
}

/// Whether the parts of the rule can be seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Open,
    Closed,
}

impl AppMenuView {
    /// `None` when no app was chosen.
    pub fn new(apps: Rc<Apps>) -> Option<Self> {
        Some(Self {
            app: apps.chosen()?,
            recent: apps.recent(),
            rule: Rule::Closed,
            monitors: displays()
                .into_iter()
                .map(|display| display.screen.monitor)
                .collect(),
            apps,
        })
    }

    fn items(&self) -> Vec<Item> {
        let files = self.recent.iter().enumerate().map(|(index, file)| Item {
            action: MenuAction::OpenRecent(index),
            icon: FILE_ICON,
            name: sanitize(&file_name(file), NAME_LIMIT),
            value: String::new(),
        });
        files
            .chain(commands(&self.app, self.apps.tiled(&self.app)))
            .chain(self.rule_items())
            .collect()
    }

    /// Ledge cannot recognise the windows of a program that Windows hides.
    fn rule_items(&self) -> Vec<Item> {
        let Some(app) = &self.app.id else {
            return Vec::new();
        };
        let icon = match self.rule {
            Rule::Open => LESS_ICON,
            Rule::Closed => MORE_ICON,
        };
        let mut items = vec![Item {
            action: MenuAction::ToggleRule,
            icon,
            name: "Rules for its windows".to_owned(),
            value: String::new(),
        }];
        if self.rule == Rule::Open {
            let effects = self.apps.rule_of(app);
            items.extend(RulePart::ALL.iter().map(|part| Item {
                action: MenuAction::StepRule(*part),
                icon: ' ',
                name: part.label().to_owned(),
                value: effects.value(*part, &self.monitors),
            }));
        }
        items
    }

    fn step_rule(&self, part: RulePart) {
        if let Some(app) = &self.app.id {
            let mut effects = self.apps.rule_of(app);
            effects.step(part, &self.monitors);
            self.apps.set_rule(app, effects);
        }
    }
}

/// What can be done with an app now.
/// `tiled` tells whether its windows share the screen by themselves, when windows do.
fn commands(app: &BarApp, tiled: Option<Switch>) -> Vec<Item> {
    let item = |action, icon, name: &str| Item {
        action,
        icon,
        name: name.to_owned(),
        value: String::new(),
    };
    let mut items = Vec::new();
    // Ledge can neither start nor pin a program that Windows hides.
    if app.id.is_some() {
        items.push(item(MenuAction::NewWindow, NEW_ICON, "New window"));
        items.push(match app.pin() {
            Some(_) => item(MenuAction::TogglePin, UNPIN_ICON, "Unpin from the bar"),
            None => item(MenuAction::TogglePin, PIN_ICON, "Pin to the bar"),
        });
    }
    items.extend(tiled.map(|switch| {
        let name = match switch {
            Switch::On => "Never tile its windows",
            Switch::Off => "Tile its windows",
        };
        item(MenuAction::ToggleTiled, TILES_ICON, name)
    }));
    let close = match app.windows.len() {
        0 => return items,
        1 => "Close the window".to_owned(),
        count => format!("Close all {count} windows"),
    };
    items.push(item(MenuAction::CloseAll, CLOSE_ICON, &close));
    items
}

impl View for AppMenuView {
    type Action = MenuAction;

    fn name(&self) -> &'static str {
        "Ledge app menu"
    }

    fn size(&self) -> PanelSize {
        let rows = self.items().iter().map(|_| ROW + GAP).sum::<f32>();
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + ROW + rows,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, MenuAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        let title = rows.row(ROW);
        let indent = Rect::new(title.x + PADDING, title.y, title.width - PADDING, ROW);
        ui.note(&sanitize(&self.app.name, NAME_LIMIT), indent, Align::Left)?;
        for item in self.items() {
            let area = rows.row(ROW);
            let slot = Slot {
                area,
                name: &item.spoken(),
                action: item.action,
            };
            ui.choice(slot, false);
            ui.icon(item.icon, Rect::new(area.x, area.y, GLYPH, ROW))?;
            let text = Rect::new(area.x + GLYPH, area.y, area.width - GLYPH - GAP, ROW);
            ui.text(&item.name, text, TextRole::Label)?;
            ui.note(&item.value, text.inset(VALUE_INSET), Align::Right)?;
        }
        Ok(())
    }

    fn act(&mut self, action: MenuAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            MenuAction::OpenRecent(index) => {
                if let Some(file) = self.recent.get(index) {
                    self.apps.open_files(&self.app, vec![file.clone()]);
                }
            }
            MenuAction::NewWindow => self.apps.launch(&self.app),
            MenuAction::TogglePin => self.apps.toggle_pin(&self.app),
            MenuAction::ToggleTiled => self.apps.toggle_tiled(&self.app),
            MenuAction::ToggleRule => {
                self.rule = match self.rule {
                    Rule::Open => Rule::Closed,
                    Rule::Closed => Rule::Open,
                };
                return Response::Redraw;
            }
            MenuAction::StepRule(part) => {
                self.step_rule(part);
                return Response::Redraw;
            }
            MenuAction::CloseAll => close_all(&self.app),
        }
        Response::Close
    }

    fn refresh(&mut self) -> bool {
        let latest = self.apps.recent();
        let has_changed = self.recent != latest;
        self.recent = latest;
        has_changed
    }
}

#[cfg(test)]
mod tests {
    use ledge_core::identity::AppId;
    use ledge_win::windows_list::WindowId;

    use super::*;
    use crate::desktop::{AppKey, AppState};

    fn app(key: AppKey, id: Option<&str>, windows: u32) -> BarApp {
        BarApp {
            key,
            id: id.map(|id| AppId(id.to_owned())),
            name: "Editor".to_owned(),
            icon: None,
            windows: (0..windows).map(WindowId::from_number).collect(),
            processes: Vec::new(),
            programs: Vec::new(),
            state: AppState::Background,
            progress: None,
            badge: None,
        }
    }

    fn names(app: &BarApp) -> Vec<String> {
        commands(app, None)
            .into_iter()
            .map(|item| item.name)
            .collect()
    }

    #[test]
    fn the_menu_offers_only_what_is_possible() {
        let pinned = app(AppKey::Pinned(AppId("a".to_owned())), Some("a"), 0);
        assert_eq!(names(&pinned), ["New window", "Unpin from the bar"]);
        let open = app(AppKey::Program("a".into()), Some("a"), 2);
        let expected = ["New window", "Pin to the bar", "Close all 2 windows"];
        assert_eq!(names(&open), expected);
        let hidden = app(AppKey::Window(WindowId::from_number(1)), None, 1);
        assert_eq!(names(&hidden), ["Close the window"]);
    }
}
