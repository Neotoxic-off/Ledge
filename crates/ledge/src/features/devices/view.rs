//! The panels behind the graphics card, the disk and the network.

use std::rc::Rc;

use ledge_core::downloads::ByteCount;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    drives::{DriveLetter, FixedDrive},
    traffic::Link,
};

use super::{Device, Devices, Known, Speeds, fullness, speed_in_words, used};
use crate::{
    bar::{Percent, color_of, draw_curve},
    features::{
        activity::view::{
            CARD, CARD_INSET, CARD_RADIUS, FIGURE, GAP, HEAD, NOTE, PADDING, ROW, SPACE, WIDTH,
            WORDS,
        },
        meters::latest,
    },
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const TITLE: f32 = 100.0;
const LINE: f32 = 24.0;
const BAR: f32 = 4.0;
/// Between the words of a drive and its bar.
const BAR_GAP: f32 = 2.0;
/// Below this, a graph of the network would make a storm of nothing.
const QUIET: u64 = 128 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicesAction {
    OpenDrive(DriveLetter),
}

pub struct DevicesView {
    devices: Rc<Devices>,
    device: Device,
    seen: u64,
}

impl DevicesView {
    pub fn new(devices: Rc<Devices>, device: Device) -> Self {
        Self {
            seen: devices.revision.get(),
            devices,
            device,
        }
    }
}

impl View for DevicesView {
    type Action = DevicesAction;

    fn name(&self) -> &'static str {
        match self.device {
            Device::Graphics => "Ledge graphics card use",
            Device::Disks => "Ledge disks",
            Device::Network => "Ledge network use",
        }
    }

    fn size(&self) -> PanelSize {
        self.devices.known().size(self.device)
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, DevicesAction>) -> Result<()> {
        self.devices.known().draw(ui, self.device)
    }

    fn act(&mut self, action: DevicesAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        let DevicesAction::OpenDrive(letter) = action;
        self.devices.open_drive(letter);
        Response::Close
    }

    fn refresh(&mut self) -> bool {
        let latest = self.devices.revision.get();
        std::mem::replace(&mut self.seen, latest) != latest
    }
}

/// How busy something is, in its card.
struct Card<'a> {
    figure: String,
    note: &'a str,
    history: Vec<Percent>,
}

impl Known {
    pub(super) fn size(&self, device: Device) -> PanelSize {
        let content = match device {
            Device::Graphics => CARD,
            Device::Network => 2.0 * CARD + GAP,
            Device::Disks => self.drives.iter().map(|_| ROW).sum::<f32>().max(ROW),
        };
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + HEAD + GAP + content,
        }
    }

    pub(super) fn draw(&self, ui: &mut Ui<'_, '_, DevicesAction>, device: Device) -> Result<()> {
        let area = self.size(device).area().inset(PADDING);
        let mut rows = Rows::new(area, GAP);
        let head = rows.row(HEAD);
        match device {
            Device::Graphics => {
                draw_head(ui, head, ("Graphics card", &self.card))?;
                draw_card(ui, rows.row(CARD), &self.graphics_card())
            }
            Device::Disks => {
                draw_head(ui, head, ("Disks", &self.free()))?;
                let mut places = Rows::new(rows.rest(), 0.0);
                self.drives
                    .iter()
                    .try_for_each(|drive| draw_drive(ui, places.row(ROW), drive))
            }
            Device::Network => {
                draw_head(ui, head, ("Network", self.link.map_or("Offline", kind_of)))?;
                draw_card(
                    ui,
                    rows.row(CARD),
                    &self.direction("Download", |one| one.download),
                )?;
                draw_card(
                    ui,
                    rows.row(CARD),
                    &self.direction("Upload", |one| one.upload),
                )
            }
        }
    }

    fn graphics_card(&self) -> Card<'static> {
        Card {
            figure: format!("{}%", latest(&self.graphics).get()),
            note: "in use",
            history: self.graphics.clone(),
        }
    }

    fn direction(&self, note: &'static str, pick: impl Fn(&Speeds) -> u64) -> Card<'static> {
        let speeds: Vec<u64> = self.speeds.iter().map(pick).collect();
        Card {
            figure: speed_in_words(speeds.last().copied().unwrap_or(0)),
            note,
            history: shares(&speeds),
        }
    }
}

/// The highest speed reaches the top of the graph.
fn shares(speeds: &[u64]) -> Vec<Percent> {
    let highest = speeds.iter().copied().fold(QUIET, u64::max);
    let share = |&speed| Percent::of_total(speed, highest);
    speeds.iter().map(share).collect()
}

const fn kind_of(link: Link) -> &'static str {
    match link {
        Link::WiFi => "Wi-Fi",
        Link::Ethernet => "Ethernet",
        Link::Mobile => "Mobile",
        Link::Vpn => "VPN",
        Link::Other => "Connected",
    }
}

fn draw_head(
    ui: &Ui<'_, '_, DevicesAction>,
    area: Rect,
    (title, detail): (&str, &str),
) -> Result<()> {
    ui.text(title, area, TextRole::BodyStrong)?;
    let right = Rect::new(area.x + TITLE, area.y, area.width - TITLE, area.height);
    ui.note(detail, right, Align::Right)
}

fn draw_card(ui: &Ui<'_, '_, DevicesAction>, place: Rect, card: &Card<'_>) -> Result<()> {
    ui.card(place, CARD_RADIUS);
    let area = place.inset(CARD_INSET);
    let figure = Rect::new(area.x, area.y, WORDS, FIGURE);
    ui.text(&card.figure, figure, TextRole::Title)?;
    let note = Rect::new(area.x, area.bottom() - NOTE, WORDS, NOTE);
    ui.note(card.note, note, Align::Left)?;
    let left = figure.right() + SPACE;
    let graph = Rect::new(left, area.y, area.right() - left, area.height);
    draw_curve(ui, &card.history, graph, ui.theme.accent)
}

fn draw_drive(ui: &mut Ui<'_, '_, DevicesAction>, area: Rect, drive: &FixedDrive) -> Result<()> {
    let name = format!("Drive {}", drive.letter);
    let sizes = [used(drive), drive.total]
        .map(|bytes| ByteCount(bytes).to_string())
        .join(" of ");
    // First, so that its light lies under the words.
    ui.region(Slot {
        area,
        name: &format!("Open {name} {sizes} used"),
        action: DevicesAction::OpenDrive(drive.letter),
    });
    let words = Rect::new(
        area.x + SPACE,
        area.y + BAR_GAP,
        area.width - 2.0 * SPACE,
        LINE,
    );
    ui.text(&name, words, TextRole::Label)?;
    let quiet = TextRole::Label.style(ui.theme.muted, Align::Right);
    ui.canvas.text(&sizes, words, &quiet)?;
    let track = Rect::new(words.x, words.bottom() + BAR_GAP, words.width, BAR);
    ui.canvas.fill(track, BAR / 2.0, ui.theme.track);
    let load = fullness(drive);
    // Never shorter than its round ends.
    let width = (track.width * load.part()).max(BAR);
    let filled = Rect::new(track.x, track.y, width, BAR);
    ui.canvas.fill(filled, BAR / 2.0, color_of(load, ui.theme));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_speed_is_the_top_of_the_graph() {
        let half_and_full = [0.5, 1.0].map(Percent::of);
        assert_eq!(shares(&[4 * QUIET, 8 * QUIET]), half_and_full);
        assert_eq!(shares(&[QUIET / 2]), [Percent::of(0.5)]);
        assert_eq!(shares(&[]), []);
    }
}
