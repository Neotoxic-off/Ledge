//! The top of the phone panel: the pairing, or the state of a paired phone.

use ledge_win::{Result, canvas::Align};

use super::{
    device::{Device, Incoming, Pairing, caller},
    view::PhoneAction,
};
use crate::{
    bar::Percent,
    ui::{Rows, Slot, TextRole, Ui},
};

const TITLE: f32 = 30.0;
const LINE: f32 = 20.0;
const TEXT: f32 = 40.0;
const BUTTON: f32 = 36.0;
const PROGRESS: f32 = 4.0;

pub fn draw_pairing(
    ui: &mut Ui<'_, '_, PhoneAction>,
    rows: &mut Rows,
    device: &Device,
) -> Result<()> {
    match &device.pairing {
        Pairing::Idle => {
            let help = device
                .notice
                .as_deref()
                .unwrap_or("This phone is not paired.");
            ui.paragraph(help, rows.row(TEXT))?;
            ui.main_button(Slot {
                area: rows.row(BUTTON),
                name: "Pair this phone",
                action: PhoneAction::Pair,
            })
        }
        Pairing::AskedHere(key) => {
            ui.paragraph("Accept on the phone if it shows this key.", rows.row(LINE))?;
            ui.text(key.as_str(), rows.row(TITLE), TextRole::Title)?;
            ui.buttons(rows.row(BUTTON), &[("Cancel", PhoneAction::Reject)])
        }
        Pairing::AskedByPhone(key) => {
            let help = "This phone asks to pair. Accept only if it shows this key.";
            ui.paragraph(help, rows.row(LINE))?;
            ui.text(key.as_str(), rows.row(TITLE), TextRole::Title)?;
            let answers = [
                ("Accept", PhoneAction::Accept),
                ("Refuse", PhoneAction::Reject),
            ];
            ui.buttons(rows.row(BUTTON), &answers)
        }
    }
}

/// The call, the files and what can be done with the phone.
pub fn draw_state(
    ui: &mut Ui<'_, '_, PhoneAction>,
    rows: &mut Rows,
    device: &Device,
) -> Result<()> {
    if let Some(call) = &device.call {
        let text = format!("{} is calling", caller(call));
        ui.text(&text, rows.row(LINE), TextRole::Strong)?;
        ui.main_button(Slot {
            area: rows.row(BUTTON),
            name: "Silence",
            action: PhoneAction::Silence,
        })?;
    }
    let actions = [
        ("Ring", PhoneAction::Ring),
        ("Send file", PhoneAction::SendFile),
        ("Send clipboard", PhoneAction::SendClipboard),
    ];
    ui.buttons(rows.row(BUTTON), &actions)?;
    if device.clipboard.is_some() {
        let copy = [("Copy what the phone copied", PhoneAction::CopyClipboard)];
        ui.buttons(rows.row(BUTTON), &copy)?;
    }
    for file in &device.incoming {
        draw_incoming(ui, rows, file)?;
    }
    if let Some(notice) = &device.notice {
        ui.note(notice, rows.row(LINE), Align::Left)?;
    }
    let more = [
        ("Received files", PhoneAction::OpenFolder),
        ("Forget this phone", PhoneAction::Unpair),
    ];
    ui.buttons(rows.row(BUTTON), &more)
}

fn draw_incoming(ui: &Ui<'_, '_, PhoneAction>, rows: &mut Rows, file: &Incoming) -> Result<()> {
    let progress = Percent::of_total(file.received, file.size);
    let text = format!("Receiving {}, {}%", file.name, progress.get());
    ui.note(&text, rows.row(LINE), Align::Left)?;
    ui.progress(rows.row(PROGRESS), progress.part());
    Ok(())
}
