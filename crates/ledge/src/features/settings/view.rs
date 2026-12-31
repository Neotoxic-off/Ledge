//! The settings panel: sections on the left, rows on the right, and one field to find a setting.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::{
    settings::Settings,
    shortcuts::{Action, Shortcut},
};
use ledge_win::{
    Result,
    canvas::Rect,
    surface::{Key, KeyPress},
};

use super::{
    draw::{Shown, cards, draw_cards, height_of},
    groups::Section,
    leaving::Leaving,
    rows::{Choice, Direction, Row, move_part, rows, toggle_quick_tile, toggle_tool, toggled},
    startup::StartupEntry,
};
use crate::{
    features::{
        PanelKind,
        outbox::{Outbox, Request},
    },
    panel::{KeyHint, PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Point, Rows, Scroll, Slot, TextField, TextRole, Ui},
};

const SIZE: PanelSize = PanelSize {
    width: 880.0,
    height: 640.0,
};
const PADDING: f32 = 12.0;
/// The column of the sections, on a sheet of its own.
const SIDE: f32 = 216.0;
const SIDE_PADDING: f32 = 10.0;
const COLUMN_GAP: f32 = 20.0;
/// Room for the thumb of the list.
const RIGHT_MARGIN: f32 = 10.0;
const TITLE: f32 = 44.0;
const FIELD: f32 = 36.0;
const FIELD_GAP: f32 = 12.0;
const SECTION: f32 = 44.0;
const SECTION_GAP: f32 = 2.0;
const TILE: f32 = 26.0;
const UNDO_TIME: Duration = Duration::from_secs(5);

const KEYS: &[KeyHint] = &[
    KeyHint::new("Ctrl+Z", "Take the last change back, for 5 s"),
    KeyHint::new("Page Up, Down", "Another section"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    Filter,
    Show(Section),
    Switch(Row),
    Step(Choice, Direction),
    /// Moves a part of the bar one place.
    Move(Row, Direction),
    EditShortcut(Action),
    ShortcutText,
    OpenLook,
    /// The first click on "Uninstall": nothing happens yet.
    AskUninstall,
    Uninstall,
    KeepLedge,
    Undo,
}

/// The shortcut being typed.
pub struct ShortcutEditor {
    pub action: Action,
    pub text: TextField,
    /// Why the text was refused.
    pub problem: String,
}

/// The settings before the last change.
struct Undo {
    settings: Rc<Settings>,
    since: Instant,
}

pub struct SettingsView {
    preferences: Rc<Preferences>,
    startup: Rc<StartupEntry>,
    outbox: Rc<Outbox>,
    filter: TextField,
    section: Section,
    editor: Option<ShortcutEditor>,
    undo: Option<Undo>,
    leaving: Leaving,
    list: Scroll,
    revision: u32,
}

impl SettingsView {
    pub fn new(
        preferences: Rc<Preferences>,
        startup: Rc<StartupEntry>,
        outbox: Rc<Outbox>,
    ) -> Self {
        startup.read();
        Self {
            preferences,
            revision: startup.revision(),
            startup,
            outbox,
            filter: TextField::default(),
            section: Section::General,
            editor: None,
            undo: None,
            leaving: Leaving::default(),
            list: Scroll::default(),
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Settings)) -> Response {
        let before = self.preferences.get();
        self.preferences.change(change);
        self.follow_startup(&before);
        self.undo = Some(Undo {
            settings: before,
            since: Instant::now(),
        });
        Response::Redraw
    }

    fn undo(&mut self) -> Response {
        let Some(undo) = self.undo.take() else {
            return Response::Ignored;
        };
        let before = self.preferences.get();
        self.preferences
            .change(|settings| *settings = undo.settings.as_ref().clone());
        self.follow_startup(&before);
        Response::Redraw
    }

    /// Tells Windows when the start with Windows has changed.
    fn follow_startup(&self, before: &Settings) {
        let switch = self.preferences.get().start_with_windows;
        if switch != before.start_with_windows {
            self.startup.set(switch);
        }
    }

    fn switch(&mut self, row: Row) -> Response {
        match row {
            Row::Startup => {
                // Windows has the last word: what it does now is what is turned over.
                let wanted = toggled(self.startup.switch());
                if self.preferences.get().start_with_windows == wanted {
                    self.startup.set(wanted);
                    return Response::Redraw;
                }
                self.change(|settings| settings.start_with_windows = wanted)
            }
            Row::Quiet => self.change(|settings| {
                settings.do_not_disturb = toggled(settings.do_not_disturb);
            }),
            Row::Banners => self.change(|settings| {
                settings.hold_windows_banners = toggled(settings.hold_windows_banners);
            }),
            Row::Module(module) => self.change(|settings| {
                let switch = toggled(settings.modules.switch(module));
                settings.modules.set_switch(module, switch);
            }),
            Row::Tool(panel) => self.change(|settings| toggle_tool(settings, panel)),
            Row::QuickTile(tile) => self.change(|settings| toggle_quick_tile(settings, tile)),
            Row::Feature(feature) => self.change(|settings| {
                let switch = toggled(settings.feature(feature));
                settings.set_feature(feature, switch);
            }),
            Row::Look | Row::Choice(_) | Row::Shortcut(_) | Row::Rules | Row::Uninstall => {
                Response::Ignored
            }
        }
    }

    fn edit_shortcut(&mut self, action: Action) -> Response {
        let shortcut = self.preferences.get().shortcuts.get(action);
        let text = shortcut.map_or_else(String::new, |shortcut| shortcut.to_string());
        self.editor = Some(ShortcutEditor {
            action,
            text: TextField::new(&text),
            problem: String::new(),
        });
        Response::Redraw
    }

    fn keep_shortcut(&mut self) -> Response {
        let Some(mut editor) = self.editor.take() else {
            return Response::Ignored;
        };
        let text = editor.text.text().trim();
        let shortcut = if text.is_empty() {
            None
        } else {
            match text.parse::<Shortcut>() {
                Ok(shortcut) => Some(shortcut),
                Err(error) => {
                    editor.problem = error.to_string();
                    self.editor = Some(editor);
                    return Response::Redraw;
                }
            }
        };
        self.change(|settings| settings.shortcuts.set(editor.action, shortcut))
    }

    fn show(&mut self, section: Section) -> Response {
        self.section = section;
        self.filter.clear();
        self.editor = None;
        self.leaving.cancel();
        self.list = Scroll::default();
        Response::Redraw
    }

    fn show_beside(&mut self, step: isize) -> Response {
        let place = Section::ALL
            .iter()
            .position(|section| *section == self.section)
            .and_then(|place| place.checked_add_signed(step));
        match place.and_then(|place| Section::ALL.get(place)) {
            Some(section) => self.show(*section),
            None => Response::Ignored,
        }
    }

    fn draw_side(&mut self, ui: &mut Ui<'_, '_, SettingsAction>, area: Rect) -> Result<()> {
        ui.card(area, ui.theme.body_radius - PADDING);
        let inner = area.inset(SIDE_PADDING);
        // Drawn first: the first control has the keyboard when the panel opens.
        ui.field(
            Slot {
                area: Rect::new(inner.x, inner.y, inner.width, FIELD),
                name: "Find a setting",
                action: SettingsAction::Filter,
            },
            &mut self.filter,
            "Find a setting",
        )?;
        let top = inner.y + FIELD + FIELD_GAP;
        let below = Rect::new(inner.x, top, inner.width, inner.bottom() - top);
        let mut lines = Rows::new(below, SECTION_GAP);
        for section in Section::ALL {
            self.draw_section(ui, lines.row(SECTION), section)?;
        }
        if self.undo.is_none() {
            return Ok(());
        }
        ui.button(Slot {
            area: Rect::new(inner.x, inner.bottom() - FIELD, inner.width, FIELD),
            name: "Undo",
            action: SettingsAction::Undo,
        })
    }

    fn draw_section(
        &self,
        ui: &mut Ui<'_, '_, SettingsAction>,
        area: Rect,
        section: Section,
    ) -> Result<()> {
        let slot = Slot {
            area,
            name: section.label(),
            action: SettingsAction::Show(section),
        };
        ui.quiet_choice(slot, section == self.section && !self.is_filtered());
        let margin = (area.height - TILE) / 2.0;
        let tile = Rect::new(area.x + margin, area.y + margin, TILE, TILE);
        ui.icon(sign_of(section), tile)?;
        let left = tile.right() + margin;
        let label = Rect::new(left, area.y, area.right() - left, area.height);
        ui.text(section.label(), label, TextRole::Body)
    }

    fn is_filtered(&self) -> bool {
        !self.filter.text().trim().is_empty()
    }

    fn draw_rows(&mut self, ui: &mut Ui<'_, '_, SettingsAction>, area: Rect) -> Result<()> {
        let settings = self.preferences.get();
        let found = rows(self.section, self.filter.text(), &settings);
        if found.is_empty() {
            return ui.paragraph("No setting has this name. Try another word.", area);
        }
        let shown = Shown {
            settings: &settings,
            startup: &self.startup,
            leaving: &self.leaving,
        };
        let (cards, editor) = (cards(&found), &mut self.editor);
        ui.scrolled(area, height_of(&cards), &mut self.list, |ui, place| {
            draw_cards(ui, place, &cards, (&shown, editor))
        })
    }

    fn edit(&mut self, action: SettingsAction, gesture: Gesture) -> Response {
        let field = match action {
            SettingsAction::Filter => &mut self.filter,
            _ => match &mut self.editor {
                Some(editor) => &mut editor.text,
                None => return Response::Ignored,
            },
        };
        if !field.apply(gesture) {
            return Response::Ignored;
        }
        if action == SettingsAction::Filter {
            self.editor = None;
            self.leaving.cancel();
            self.list = Scroll::default();
        }
        Response::Redraw
    }
}

impl View for SettingsView {
    type Action = SettingsAction;

    fn name(&self) -> &'static str {
        "Ledge settings"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, SettingsAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        self.draw_side(ui, Rect::new(area.x, area.y, SIDE, area.height))?;
        let left = area.x + SIDE + COLUMN_GAP;
        let title = Rect::new(left, area.y, area.right() - left - RIGHT_MARGIN, TITLE);
        let name = if self.is_filtered() {
            "Results"
        } else {
            self.section.label()
        };
        ui.text(name, title, TextRole::Heading)?;
        let height = area.bottom() - title.bottom();
        self.draw_rows(ui, Rect::new(left, title.bottom(), title.width, height))
    }

    fn act(&mut self, action: SettingsAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (SettingsAction::Filter | SettingsAction::ShortcutText, _) => {
                self.edit(action, gesture)
            }
            (_, Gesture::Click) => self.click(action),
            _ => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.control_character() == Some('Z') {
            return self.undo();
        }
        match press.key {
            Key::Enter => self.keep_shortcut(),
            Key::Escape if self.editor.take().is_some() => Response::Redraw,
            Key::Escape if self.leaving.cancel() => Response::Redraw,
            Key::PageUp => self.show_beside(-1),
            Key::PageDown => self.show_beside(1),
            _ => Response::Ignored,
        }
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.list.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let is_late = self
            .undo
            .take_if(|undo| undo.since.elapsed() >= UNDO_TIME)
            .is_some();
        let has_changed = self.revision != self.startup.revision();
        self.revision = self.startup.revision();
        is_late || has_changed
    }
}

impl SettingsView {
    fn click(&mut self, action: SettingsAction) -> Response {
        match action {
            SettingsAction::Show(section) => self.show(section),
            SettingsAction::Switch(row) => self.switch(row),
            SettingsAction::Step(choice, direction) => {
                self.change(|settings| choice.step(settings, direction))
            }
            SettingsAction::Move(row, direction) => {
                self.change(|settings| move_part(settings, row, direction))
            }
            SettingsAction::EditShortcut(action) => self.edit_shortcut(action),
            SettingsAction::OpenLook => {
                self.outbox.push(Request::Open(PanelKind::Look));
                Response::Close
            }
            SettingsAction::AskUninstall => {
                self.leaving = Leaving::Asked;
                Response::Redraw
            }
            SettingsAction::KeepLedge => {
                self.leaving.cancel();
                Response::Redraw
            }
            SettingsAction::Uninstall if self.leaving.confirm() => Response::Close,
            SettingsAction::Uninstall => Response::Redraw,
            SettingsAction::Undo => self.undo(),
            SettingsAction::Filter | SettingsAction::ShortcutText => Response::Ignored,
        }
    }
}

const fn sign_of(section: Section) -> char {
    match section {
        Section::General => '\u{E713}',
        Section::Bar => '\u{E90E}',
        Section::Tools => '\u{E8F1}',
        Section::Windows => '\u{E737}',
        Section::Features => '\u{E734}',
        Section::Shortcuts => '\u{E765}',
    }
}
