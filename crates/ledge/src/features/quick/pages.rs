//! The pages behind the arrows of the tiles: the choices are made in place, without the settings of Windows.

use ledge_win::{
    Result,
    audio::DeviceRole,
    canvas::{Align, Rect},
    power::PowerChoice,
};

use super::{
    draw::{QuickUi, Shown},
    tile::choice_words,
    view::QuickAction,
};
use crate::ui::{Rows, Slot, TextRole};

pub const HEADER: f32 = 40.0;
pub const ROW: f32 = 56.0;
pub const GAP: f32 = 6.0;
const INSET: f32 = 16.0;
const SIGN: f32 = 40.0;
const LINE: f32 = 20.0;
pub const FOOT: f32 = 40.0;
const BACK: char = '\u{E72B}';
const CHECK: char = '\u{E73E}';
const SPEAKER: char = '\u{E7F5}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Sound,
    Power,
    Wifi,
    Bluetooth,
}

/// One choice of a page.
pub struct Choice<'a> {
    pub name: &'a str,
    pub detail: &'a str,
    pub sign: char,
    pub action: QuickAction,
    pub is_chosen: bool,
}

pub fn draw_sound(ui: &mut QuickUi<'_, '_>, area: Rect, shown: &Shown) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    draw_header(ui, rows.row(HEADER), "Sound output")?;
    let outputs = &shown.sound.outputs;
    if outputs.is_empty() {
        ui.note("Connect a sound device", rows.row(ROW), Align::Center)?;
    }
    // As many as fit above the button: the sound panel has them all.
    let room = area.height - HEADER - FOOT - 2.0 * GAP;
    let lefts = std::iter::successors(Some(room), |left| Some(left - ROW - GAP));
    for ((index, device), _) in outputs
        .iter()
        .enumerate()
        .zip(lefts.take_while(|left| *left >= ROW))
    {
        let is_chosen = device.role == DeviceRole::Default;
        let choice = Choice {
            name: &device.name,
            detail: if is_chosen { "Plays now" } else { "Available" },
            sign: SPEAKER,
            action: QuickAction::UseOutput(index),
            is_chosen,
        };
        draw_choice(ui, rows.row(ROW), &choice)?;
    }
    draw_foot(ui, area, ("Mixer and microphones", QuickAction::OpenMixer))
}

pub fn draw_power(ui: &mut QuickUi<'_, '_>, area: Rect, shown: &Shown) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    draw_header(ui, rows.row(HEADER), "Power mode")?;
    for choice in PowerChoice::ALL {
        let (sign, detail) = words_of(choice);
        let row = Choice {
            name: choice_words(choice),
            detail,
            sign,
            action: QuickAction::ChoosePower(choice),
            is_chosen: shown.state.power_choice == Some(choice),
        };
        draw_choice(ui, rows.row(ROW), &row)?;
    }
    draw_foot(ui, area, ("Power settings", QuickAction::PowerSettings))
}

const fn words_of(choice: PowerChoice) -> (char, &'static str) {
    match choice {
        PowerChoice::BestEfficiency => ('\u{EC48}', "Quiet and cool, a little slower"),
        PowerChoice::Balanced => ('\u{EC49}', "Fast when a program needs it"),
        PowerChoice::BestPerformance => ('\u{EC4A}', "Always ready, uses more power"),
    }
}

pub fn draw_header(ui: &mut QuickUi<'_, '_>, area: Rect, title: &str) -> Result<()> {
    let back = Slot {
        area: Rect::new(area.x, area.y, SIGN, area.height),
        name: "Back",
        action: QuickAction::Show(Page::Home),
    };
    ui.icon_button(back, BACK)?;
    let left = area.x + SIGN + GAP;
    let words = Rect::new(left, area.y, area.right() - left, area.height);
    ui.text(title, words, TextRole::Heading)
}

pub fn draw_choice(ui: &mut QuickUi<'_, '_>, area: Rect, choice: &Choice<'_>) -> Result<()> {
    let slot = Slot {
        area,
        name: choice.name,
        action: choice.action,
    };
    ui.tinted(slot, choice.is_chosen);
    ui.icon(choice.sign, sign_place(area))?;
    let left = area.x + SIGN + INSET;
    let width = area.right() - SIGN - left;
    let top = area.y + (area.height - 2.0 * LINE) / 2.0;
    let name = Rect::new(left, top, width, LINE);
    ui.text(choice.name, name, TextRole::Strong)?;
    let detail = Rect::new(left, name.bottom(), width, LINE);
    ui.note(choice.detail, detail, Align::Left)?;
    if choice.is_chosen {
        let mark = Rect::new(area.right() - SIGN, area.y, SIGN, area.height);
        ui.icon(CHECK, mark)?;
    }
    Ok(())
}

/// Where the sign of a row is.
pub const fn sign_place(row: Rect) -> Rect {
    Rect::new(row.x, row.y, SIGN + INSET, row.height)
}

pub fn draw_foot(
    ui: &mut QuickUi<'_, '_>,
    area: Rect,
    (name, action): (&str, QuickAction),
) -> Result<()> {
    ui.button(Slot {
        area: Rect::new(area.x, area.bottom() - FOOT, area.width, FOOT),
        name,
        action,
    })
}
