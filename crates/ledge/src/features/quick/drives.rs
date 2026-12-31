//! The drives that can be taken away: one row for each, with a button that lets it go.

use std::borrow::Cow;

use ledge_core::downloads::ByteCount;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    drives::{Drive, DriveKind},
};

use super::{
    Command,
    draw::{LINE, QuickUi},
    view::QuickAction,
};
use crate::ui::{Slot, TextRole};

pub const ROW: f32 = 44.0;
const STICK: char = '\u{E88E}';
const DISK: char = '\u{EDA2}';
const EJECT: char = '\u{F847}';

/// How far the last request to eject a drive went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Leaving {
    #[default]
    NotAsked,
    Asked,
    /// A file of it is open.
    InUse,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveRow {
    pub drive: Drive,
    pub leaving: Leaving,
}

impl DriveRow {
    /// Keeps what the row of the same drive said before.
    pub fn new(drive: Drive, former: &[Self]) -> Self {
        let same = former
            .iter()
            .find(|row| row.drive.letter == drive.letter && row.drive.label == drive.label);
        Self {
            leaving: same.map_or(Leaving::NotAsked, |row| row.leaving),
            drive,
        }
    }

    fn name(&self) -> String {
        let Drive { letter, label, .. } = &self.drive;
        if label.is_empty() {
            letter.to_string()
        } else {
            format!("{label} ({letter})")
        }
    }

    fn detail(&self) -> Cow<'static, str> {
        match self.leaving {
            Leaving::NotAsked => {
                let Drive { free, total, .. } = self.drive;
                format!("{} free of {}", size(free), size(total)).into()
            }
            Leaving::Asked => "Ejecting".into(),
            Leaving::InUse => "In use: close its files first".into(),
            Leaving::Refused => "Windows did not eject it".into(),
        }
    }

    pub fn draw(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        let (name, detail) = (self.name(), self.detail());
        let open = Slot {
            area,
            name: &format!("Open {name}: {detail}"),
            action: QuickAction::Run(Command::OpenDrive(self.drive.letter)),
        };
        ui.tinted(open, false);
        let sign = match self.drive.kind {
            DriveKind::Removable => STICK,
            DriveKind::Disk => DISK,
        };
        ui.icon(sign, Rect::new(area.x, area.y, ROW, ROW))?;
        let top = area.y + (ROW - 2.0 * LINE) / 2.0;
        let line = Rect::new(area.x + ROW, top, area.width - 2.0 * ROW, LINE);
        ui.text(&name, line, TextRole::Strong)?;
        let below = Rect::new(line.x, line.bottom(), line.width, LINE);
        ui.note(&detail, below, Align::Left)?;
        // After the row: where two controls overlap, the last one gets the click.
        let eject = Slot {
            area: Rect::new(line.right(), area.y, ROW, ROW),
            name: &format!("Eject {name}"),
            action: QuickAction::Eject(self.drive.letter),
        };
        ui.icon_button(eject, EJECT)
    }
}

/// `12 GB` instead of `12.0 GB`.
fn size(bytes: u64) -> String {
    ByteCount(bytes).to_string().replace(".0 ", " ")
}

#[cfg(test)]
mod tests {
    use ledge_win::drives::DriveLetter;

    use super::*;

    const GB: u64 = 1 << 30;

    fn drive(label: &str) -> Drive {
        Drive {
            letter: DriveLetter('E'),
            label: label.to_owned(),
            kind: DriveKind::Removable,
            free: 12 * GB,
            total: 64 * GB,
        }
    }

    #[test]
    fn a_row_tells_its_room_until_something_happens() {
        let mut row = DriveRow::new(drive("Photos"), &[]);
        assert_eq!(row.name(), "Photos (E:)");
        assert_eq!(row.detail(), "12 GB free of 64 GB");
        row.leaving = Leaving::InUse;
        assert_eq!(row.detail(), "In use: close its files first");
        assert_eq!(DriveRow::new(drive(""), &[]).name(), "E:");
    }

    #[test]
    fn another_drive_with_the_same_letter_starts_afresh() {
        let mut former = DriveRow::new(drive("Photos"), &[]);
        former.leaving = Leaving::InUse;
        let former = [former];
        let leaving = |label| DriveRow::new(drive(label), &former).leaving;
        assert_eq!(leaving("Photos"), Leaving::InUse);
        assert_eq!(leaving("Music"), Leaving::NotAsked);
    }
}
