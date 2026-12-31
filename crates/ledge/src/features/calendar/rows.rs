//! One item of the agenda on a line, in the calendar and in the day.

use ledge_core::{
    agenda::{Item, Kind},
    notes::Check,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Notice, tasks::is_task};
use crate::hour::hour;
use crate::ui::{Slot, TextRole, Ui, draw_icon};

const CHECK: f32 = 32.0;
const BUTTON: f32 = 32.0;
const PRICE: f32 = 88.0;
const DISMISS: f32 = 76.0;
const GAP: f32 = 8.0;
/// Room for the button that brings an item back.
const UNDO: f32 = 120.0;
const DELETE_ICON: char = '\u{E74D}';
const BELL_ICON: char = '\u{EA8F}';

/// What the controls of a row do.
#[derive(Debug, Clone, Copy)]
pub struct RowActions<A> {
    pub toggle: A,
    pub edit: A,
    pub remove: A,
}

/// A thing to do has a box to tick; a bill shows its price.
pub fn draw_item<A: Copy>(
    ui: &mut Ui<'_, '_, A>,
    row: Rect,
    item: &Item,
    actions: RowActions<A>,
) -> Result<()> {
    let lead = Rect::new(row.x, row.y, CHECK, row.height);
    if is_task(item) {
        let check = if item.switch.is_on() {
            Check::Open
        } else {
            Check::Done
        };
        ui.check_box(lead, check, actions.toggle)?;
    }
    let delete = Rect::new(row.right() - BUTTON, row.y, BUTTON, row.height);
    let price = match &item.kind {
        Kind::Bill(price) | Kind::Subscription(price) => price.to_string(),
        Kind::Event | Kind::Reminder | Kind::Alarm => String::new(),
    };
    let reserved = if price.is_empty() { 0.0 } else { PRICE };
    let place = Rect::new(delete.x - reserved - GAP, row.y, reserved, row.height);
    let title = Rect::new(
        lead.right() + GAP,
        row.y,
        place.x - lead.right() - 2.0 * GAP,
        row.height,
    );
    ui.region(Slot {
        area: Rect::new(lead.right(), row.y, delete.x - lead.right(), row.height),
        name: &format!("Change {}", item.title),
        action: actions.edit,
    });
    ui.text(&item.title, title, TextRole::Label)?;
    ui.note(&price, place, Align::Right)?;
    draw_delete(ui, delete, &item.title, actions.remove)
}

pub fn draw_delete<A>(ui: &mut Ui<'_, '_, A>, area: Rect, title: &str, remove: A) -> Result<()> {
    let name = &format!("Delete {title}");
    let slot = Slot {
        area,
        name,
        action: remove,
    };
    ui.icon_button(slot, DELETE_ICON)
}

/// What was deleted last, with the way back.
pub fn draw_deleted<A: Copy>(
    ui: &mut Ui<'_, '_, A>,
    line: Rect,
    title: &str,
    restore: A,
) -> Result<()> {
    ui.button_row(line, &[("Undo", restore)])?;
    let text = Rect::new(line.x + UNDO, line.y, line.width - UNDO, line.height);
    ui.note(&format!("Deleted “{title}”"), text, Align::Left)
}

/// Something due, until the user has seen it.
pub fn draw_notice<A>(
    ui: &mut Ui<'_, '_, A>,
    row: Rect,
    notice: &Notice,
    dismiss: A,
) -> Result<()> {
    ui.canvas
        .fill(row, ui.theme.control_radius, ui.theme.raised);
    let icon = Rect::new(row.x, row.y, CHECK, row.height);
    draw_icon(ui.canvas, BELL_ICON, icon, ui.theme.accent)?;
    let button = Rect::new(row.right() - DISMISS, row.y, DISMISS, row.height);
    let text = Rect::new(
        icon.right() + GAP,
        row.y,
        button.x - icon.right() - 2.0 * GAP,
        row.height,
    );
    let line = format!("{}  {}", hour(notice.at.time()), notice.title);
    ui.canvas.alert(&line);
    ui.text(&line, text, TextRole::Strong)?;
    ui.button(Slot {
        area: button,
        name: "Dismiss",
        action: dismiss,
    })
}
