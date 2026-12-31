//! How the rows of the settings are drawn: groups of rows on cards, each with its control.

use ledge_core::{settings::Settings, shortcuts::Action};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    groups::{Group, detail_of},
    leaving::Leaving,
    rows::{Choice, Direction, Row, conflict},
    startup::StartupEntry,
    view::{SettingsAction, ShortcutEditor},
};
use crate::ui::{Slot, TextRole, Ui, sign_of};

const ROW: f32 = 56.0;
/// The name of a group, above its card.
const NAME: f32 = 32.0;
const GROUP_GAP: f32 = 12.0;
const CARD_RADIUS: f32 = 16.0;
const HAIRLINE: f32 = 1.0;
/// Between the card and the light on one of its rows, so that both corners share a centre.
const ROW_INSET: f32 = 4.0;
const INSET: f32 = 16.0;
const LINE: f32 = 19.0;
const BUTTON: f32 = 32.0;
const VALUE: f32 = 112.0;
const SHORTCUT: f32 = 184.0;
const MARGIN: f32 = 12.0;
const TILE: f32 = 20.0;
const TILE_GAP: f32 = 12.0;
const PREVIOUS_ICON: char = '\u{E76B}';
const NEXT_ICON: char = '\u{E76C}';
const UP_ICON: char = '\u{E70E}';
const DOWN_ICON: char = '\u{E70D}';

type SettingsUi<'frame, 'painter> = Ui<'frame, 'painter, SettingsAction>;

/// What the rows show.
pub struct Shown<'a> {
    pub settings: &'a Settings,
    pub startup: &'a StartupEntry,
    pub leaving: &'a Leaving,
}

/// The rows of a card.
pub struct Card<'a> {
    group: Group,
    rows: &'a [Row],
}

impl Card<'_> {
    fn height(&self) -> f32 {
        NAME + self.rows.iter().map(|_| ROW).sum::<f32>()
    }
}

/// Splits rows that are already in order.
pub fn cards(rows: &[Row]) -> Vec<Card<'_>> {
    rows.chunk_by(|one, other| Group::of(*one) == Group::of(*other))
        .filter_map(|rows| {
            let group = Group::of(*rows.first()?);
            Some(Card { group, rows })
        })
        .collect()
}

pub fn height_of(cards: &[Card<'_>]) -> f32 {
    cards.iter().map(|card| card.height() + GROUP_GAP).sum()
}

pub fn draw_cards(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    cards: &[Card<'_>],
    (shown, editor): (&Shown<'_>, &mut Option<ShortcutEditor>),
) -> Result<()> {
    let mut top = area.y;
    for card in cards {
        let name = Rect::new(area.x + INSET, top, area.width - 2.0 * INSET, NAME);
        ui.note(card.group.label(), name, Align::Left)?;
        let sheet = Rect::new(area.x, name.bottom(), area.width, card.height() - NAME);
        ui.card(sheet, CARD_RADIUS);
        let mut line = Rect::new(sheet.x, sheet.y, sheet.width, ROW);
        for (index, row) in card.rows.iter().enumerate() {
            if index > 0 {
                let left = line.x + INSET;
                let border = Rect::new(left, line.y, line.right() - INSET - left, HAIRLINE);
                ui.canvas.fill(border, 0.0, ui.theme.track.with_alpha(0.08));
            }
            draw_row(ui, line, *row, shown, editor)?;
            line.y += ROW;
        }
        top += card.height() + GROUP_GAP;
    }
    Ok(())
}

fn draw_row(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    row: Row,
    shown: &Shown<'_>,
    editor: &mut Option<ShortcutEditor>,
) -> Result<()> {
    let settings = shown.settings;
    match row {
        Row::Uninstall => shown.leaving.draw(ui, area),
        Row::Rules => {
            draw_name(ui, area, row.label(), detail_of(row))?;
            let count = settings.window_rules.len().to_string();
            let style = TextRole::Strong.style(ui.theme.text, Align::Center);
            ui.canvas.text(&count, control(area, VALUE), &style)
        }
        Row::Look => {
            draw_name(ui, area, row.label(), detail_of(row))?;
            ui.button(Slot {
                area: control(area, VALUE),
                name: "Open",
                action: SettingsAction::OpenLook,
            })
        }
        Row::Choice(choice) => draw_choice(ui, area, (choice, row), settings),
        Row::Shortcut(action) => {
            let edited = editor.as_mut().filter(|editor| editor.action == action);
            match edited {
                Some(typed) => draw_editor(ui, area, row, typed),
                None => draw_shortcut(ui, area, action, settings),
            }
        }
        Row::Module(_) | Row::Tool(_) | Row::QuickTile(_) => draw_part(ui, area, row, settings),
        Row::Startup => {
            let detail = if shown.startup.is_blocked() {
                "Switched off in the Task Manager"
            } else {
                detail_of(row)
            };
            draw_switch(ui, area, (row, detail), shown.startup.switch().is_on())
        }
        Row::Quiet | Row::Banners | Row::Feature(_) => {
            draw_switch(ui, area, (row, detail_of(row)), row.is_on(settings))
        }
    }
}

/// The name of a row over what it does.
pub fn draw_name(ui: &SettingsUi<'_, '_>, area: Rect, name: &str, detail: &str) -> Result<()> {
    let left = area.x + INSET;
    let width = area.width - SHORTCUT - 2.0 * INSET;
    let line = |top| Rect::new(left, top, width, LINE);
    let middle = area.y + area.height / 2.0;
    if detail.is_empty() {
        return ui.text(name, line(middle - LINE / 2.0), TextRole::Body);
    }
    ui.text(name, line(middle - LINE), TextRole::Body)?;
    ui.note(detail, line(middle), Align::Left)
}

/// The place of a control of this width, on the right of a row.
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
    (row, detail): (Row, &str),
    is_on: bool,
) -> Result<()> {
    let slot = Slot {
        area: area.inset(ROW_INSET),
        name: row.label(),
        action: SettingsAction::Switch(row),
    };
    ui.switch(slot, control(area, VALUE), is_on);
    draw_name(ui, area, row.label(), detail)
}

fn draw_choice(
    ui: &mut SettingsUi<'_, '_>,
    area: Rect,
    (choice, row): (Choice, Row),
    settings: &Settings,
) -> Result<()> {
    let name = row.label();
    draw_name(ui, area, name, detail_of(row))?;
    let place = control(area, VALUE + 2.0 * BUTTON);
    ui.card(place, place.height / 2.0);
    let value = Rect::new(place.x + BUTTON, place.y, VALUE, place.height);
    let style = TextRole::Strong.style(ui.theme.text, Align::Center);
    ui.canvas.text(&choice.value(settings), value, &style)?;
    for (word, glyph, left, direction) in [
        ("previous", PREVIOUS_ICON, place.x, Direction::Previous),
        ("next", NEXT_ICON, value.right(), Direction::Next),
    ] {
        let slot = Slot {
            area: Rect::new(left, place.y, BUTTON, place.height),
            name: &format!("{name}: {word}"),
            action: SettingsAction::Step(choice, direction),
        };
        ui.icon_button(slot, glyph)?;
    }
    Ok(())
}

/// A part of the bar or of the quick settings: a switch, and two buttons that move it while it is there.
fn draw_part(ui: &mut SettingsUi<'_, '_>, area: Rect, row: Row, settings: &Settings) -> Result<()> {
    let is_on = row.is_on(settings);
    let mut line = area;
    if let Row::Tool(panel) = row {
        let place = Rect::new(area.x + INSET, area.y, TILE, area.height);
        ui.icon(sign_of(panel), place)?;
        line.x += TILE + TILE_GAP;
        line.width -= TILE + TILE_GAP;
    }
    draw_switch(ui, line, (row, detail_of(row)), is_on)?;
    if !is_on {
        return Ok(());
    }
    let mut left = control(area, VALUE).x;
    for (word, glyph, direction) in [
        ("earlier", UP_ICON, Direction::Previous),
        ("later", DOWN_ICON, Direction::Next),
    ] {
        let slot = Slot {
            area: Rect::new(left, area.y, BUTTON, area.height),
            name: &format!("{} {word}", row.label()),
            action: SettingsAction::Move(row, direction),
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
