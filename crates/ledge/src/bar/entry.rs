//! The square controls that the status and the tray are made of.

use ledge_win::{
    Result,
    canvas::{Align, Image, Rect, TextStyle},
};

use super::{content::PillAction, layout::BAR_HEIGHT};
use crate::{
    features::PanelKind,
    ui::{Slot, TextRole, Ui, draw_icon},
};

pub const PADDING: f32 = 4.0;
pub const SLOT: f32 = 36.0;
pub const SLOT_INSET: f32 = 4.0;
const PICTURE: f32 = 18.0;
/// The size of a sign of the icon font.
const SYMBOL: f32 = 18.0;
/// Shown for a program without a picture.
const UNKNOWN_APP: char = '\u{ECAA}';
const BADGE: Rect = Rect::new(18.0, 6.0, 16.0, 14.0);
const MOST_COUNTED: usize = 9;

pub enum Sign {
    Symbol(char),
    Picture(Option<Image>),
    Word(String),
}

pub struct Entry {
    pub action: PillAction,
    pub name: String,
    pub sign: Sign,
    pub badge: Option<String>,
}

impl Entry {
    pub fn new(action: PillAction, name: &str, sign: Sign) -> Self {
        Self {
            action,
            name: name.to_owned(),
            sign,
            badge: None,
        }
    }

    pub fn panel(panel: PanelKind, name: &str, symbol: char) -> Self {
        Self::new(PillAction::TogglePanel(panel), name, Sign::Symbol(symbol))
    }

    /// Adds the number of what waits for the user, when something does.
    pub fn counted(panel: PanelKind, name: &str, symbol: char, count: usize) -> Self {
        if count == 0 {
            return Self::panel(panel, name, symbol);
        }
        let badge = badge_text(count);
        Self {
            badge: Some(badge.clone()),
            ..Self::panel(panel, &format!("{name}, {badge} new"), symbol)
        }
    }
}

/// The room that this many controls take, with the padding of the pill.
pub fn width_of(entries: &[Entry]) -> f32 {
    entries.iter().map(|_| SLOT).sum::<f32>() + 2.0 * PADDING
}

/// Draws the controls from left to right.
pub fn draw_entries(ui: &mut Ui<'_, '_, PillAction>, entries: &[Entry], start: f32) -> Result<()> {
    let mut left = start + PADDING;
    for entry in entries {
        draw_entry(ui, entry, left)?;
        left += SLOT;
    }
    Ok(())
}

pub fn badge_text(count: usize) -> String {
    if count > MOST_COUNTED {
        format!("{MOST_COUNTED}+")
    } else {
        count.to_string()
    }
}

fn draw_entry(ui: &mut Ui<'_, '_, PillAction>, entry: &Entry, left: f32) -> Result<()> {
    let area = Rect::new(left, SLOT_INSET, SLOT, BAR_HEIGHT - 2.0 * SLOT_INSET);
    ui.region(Slot {
        area,
        name: &entry.name,
        action: entry.action,
    });
    let color = ui.theme.text;
    match &entry.sign {
        Sign::Symbol(icon) => {
            let style = TextStyle {
                size: SYMBOL,
                ..TextRole::Icon.style(color, Align::Center)
            };
            ui.canvas
                .text(icon.encode_utf8(&mut [0; 4]), area, &style)?;
        }
        Sign::Word(word) => {
            let style = TextRole::Strong.style(color, Align::Center);
            ui.canvas.text(word, area, &style)?;
        }
        Sign::Picture(Some(image)) => {
            let top = area.y + (area.height - PICTURE) / 2.0;
            let place = Rect::new(left + (SLOT - PICTURE) / 2.0, top, PICTURE, PICTURE);
            ui.canvas.image(image, place, 1.0);
        }
        Sign::Picture(None) => draw_icon(ui.canvas, UNKNOWN_APP, area, color)?,
    }
    match &entry.badge {
        Some(count) => draw_badge(ui, count, left),
        None => Ok(()),
    }
}

pub fn draw_badge(ui: &Ui<'_, '_, PillAction>, count: &str, left: f32) -> Result<()> {
    let area = Rect::new(left + BADGE.x, BADGE.y, BADGE.width, BADGE.height);
    ui.canvas.fill(area, area.height / 2.0, ui.theme.accent);
    let style = TextRole::Caption.style(ui.theme.on_accent, Align::Center);
    ui.canvas.text(count, area, &style)
}
