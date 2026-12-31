//! One row of the settings: its name on the left, its control on the right.

use ledge_core::{
    settings::{Module, Settings},
    shortcuts::Action,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    leaving::Leaving,
    rows::{Choice, Direction, Row, conflict},
    startup::StartupEntry,
    view::{SettingsAction, ShortcutEditor},
};
use crate::ui::{Slot, TextRole, Ui};

const INSET: f32 = 12.0;
const BUTTON: f32 = 36.0;
const VALUE: f32 = 128.0;
const SHORTCUT: f32 = 200.0;
const MARGIN: f32 = 8.0;
const PREVIOUS_ICON: char = '\u{E76B}';
const NEXT_ICON: char = '\u{E76C}';
const UP_ICON: char = '\u{E70E}';
const DOWN_ICON: char = '\u{E70D}';

type SettingsUi<'a, 'b> = Ui<'a, 'b, SettingsAction>;

/// What the rows show.
pub struct Shown<'a> {
    pub settings: &'a Settings,
    pub startup: &'a StartupEntry,
    pub leaving: &'a Leaving,
}

pub fn draw_row(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    row: Row,
    shown: &Shown<'_>,
    editor: Option<&mut ShortcutEditor>,
) -> Result<()> {
    let settings = shown.settings;
    match row {
        Row::Startup => {
            let name = if shown.startup.is_blocked() {
                "Start with Windows: switched off in Task Manager"
            } else {
                row.label()
            };
            draw_switch(ui, area, (row, name), shown.startup.switch().is_on())
        }
        Row::Quiet => {
            let is_on = settings.do_not_disturb.is_on();
            draw_switch(ui, area, (row, row.label()), is_on)
        }
        Row::Banners => {
            let is_on = settings.hold_windows_banners.is_on();
            draw_switch(ui, area, (row, row.label()), is_on)
        }
        Row::Uninstall => shown.leaving.draw(ui, area),
        Row::Look => {
            draw_name(ui, area, row.label(), "")?;
            ui.button(Slot {
                area: control(area, VALUE),
                name: "Open",
                action: SettingsAction::OpenLook,
            })
        }
        Row::Choice(choice) => draw_choice(ui, area, (choice, row.label()), settings),
        Row::Module(module) => draw_module(ui, area, module, settings),
        Row::Feature(feature) => draw_switch(
            ui,
            area,
            (row, row.label()),
            settings.feature(feature).is_on(),
        ),
        Row::Shortcut(action) => match editor {
            Some(editor) => draw_editor(ui, area, row, editor),
            None => draw_shortcut(ui, area, action, settings),
        },
    }
}

pub fn draw_name(ui: &SettingsUi<'_, '_>, area: Rect, name: &str, detail: &str) -> Result<()> {
    let left = area.x + INSET;
    let width = area.width - SHORTCUT - 2.0 * INSET;
    if detail.is_empty() {
        let line = Rect::new(left, area.y, width, area.height);
        return ui.text(name, line, TextRole::Label);
    }
    let half = area.height / 2.0;
    ui.text(name, Rect::new(left, area.y, width, half), TextRole::Label)?;
    let below = Rect::new(left, area.y + half, width, half);
    ui.note(detail, below, Align::Left)
}

pub fn control(area: Rect, width: f32) -> Rect {
    Rect::new(
        area.right() - width - INSET,
        area.y + MARGIN,
        width,
        area.height - 2.0 * MARGIN,
    )
}

fn draw_switch(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    (row, name): (Row, &str),
    is_on: bool,
) -> Result<()> {
    let slot = Slot {
        area,
        name,
        action: SettingsAction::Switch(row),
    };
    ui.toggle(slot, is_on)
}

fn draw_choice(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    (choice, name): (Choice, &str),
    settings: &Settings,
) -> Result<()> {
    draw_name(ui, area, name, "")?;
    let place = control(area, VALUE + 2.0 * BUTTON);
    let value = Rect::new(place.x + BUTTON, place.y, VALUE, place.height);
    let style = TextRole::Strong.style(ui.theme.text, Align::Center);
    ui.canvas.text(&choice.value(settings), value, &style)?;
    let previous = Slot {
        area: Rect::new(place.x, place.y, BUTTON, place.height),
        name: &format!("{name}: previous"),
        action: SettingsAction::Step(choice, Direction::Previous),
    };
    ui.icon_button(previous, PREVIOUS_ICON)?;
    let next = Slot {
        area: Rect::new(value.right(), place.y, BUTTON, place.height),
        name: &format!("{name}: next"),
        action: SettingsAction::Step(choice, Direction::Next),
    };
    ui.icon_button(next, NEXT_ICON)
}

fn draw_module(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    module: Module,
    settings: &Settings,
) -> Result<()> {
    let switch = Rect::new(area.x, area.y, area.width - 2.0 * BUTTON, area.height);
    let is_on = settings.modules.switch(module).is_on();
    let row = Row::Module(module);
    draw_switch(ui, switch, (row, row.label()), is_on)?;
    if !is_on {
        return Ok(());
    }
    let mut left = switch.right();
    for (word, glyph, direction) in [
        ("earlier", UP_ICON, Direction::Previous),
        ("later", DOWN_ICON, Direction::Next),
    ] {
        let slot = Slot {
            area: Rect::new(left, area.y, BUTTON, area.height),
            name: &format!("{} {word}", module.label()),
            action: SettingsAction::Move(module, direction),
        };
        ui.icon_button(slot, glyph)?;
        left += BUTTON;
    }
    Ok(())
}

fn draw_shortcut(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    action: Action,
    settings: &Settings,
) -> Result<()> {
    let warning = conflict(settings, action).unwrap_or_default();
    draw_name(ui, area, action.label(), &warning)?;
    let shortcut = settings.shortcuts.get(action);
    let name = shortcut.map_or_else(|| "None".to_owned(), |shortcut| shortcut.to_string());
    ui.button(Slot {
        area: control(area, SHORTCUT),
        name: &name,
        action: SettingsAction::EditShortcut(action),
    })
}

fn draw_editor(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    row: Row,
    editor: &mut ShortcutEditor,
) -> Result<()> {
    let detail = if editor.problem.is_empty() {
        "Press Enter to keep it, leave it empty for none"
    } else {
        &editor.problem
    };
    ui.canvas.alert(&editor.problem);
    draw_name(ui, area, row.label(), detail)?;
    ui.field(
        Slot {
            area: control(area, SHORTCUT),
            name: "Shortcut",
            action: SettingsAction::ShortcutText,
        },
        &mut editor.text,
        "Win+Alt+N",
    )
}
