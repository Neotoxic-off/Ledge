//! The pages of the Wi-Fi networks and of the Bluetooth devices.

use ledge_win::{
    Result,
    bluetooth::Link,
    canvas::{Align, Flow, Rect, TextStyle},
    radios::Wireless,
    wifi::{Bond, Signal},
};

use super::{
    Command, Tile,
    draw::{QuickUi, Shown},
    nearby::{Notice, bluetooth_notice, bond_words, device_sign, signal_sign, wifi_notice},
    pages::{Choice, FOOT, GAP, HEADER, ROW, draw_choice, draw_foot, draw_header, sign_place},
    view::QuickAction,
};
use crate::ui::{Rows, Scroll, TextRole, draw_icon};

const MISSING_BARS: f32 = 0.25;
/// A sentence in the middle of a page, under its sign.
const MESSAGE: f32 = 100.0;
const MESSAGE_SIGN: f32 = 40.0;
const MESSAGE_INSET: f32 = 32.0;

pub fn draw_wifi(ui: &mut QuickUi<'_, '_>, area: Rect, shown: &mut Shown) -> Result<()> {
    let networks = shown.state.nearby.networks.found();
    let rows = networks.iter().enumerate().map(|(index, network)| Choice {
        name: &network.name,
        detail: bond_words(network.bond),
        sign: signal_sign(network.signal),
        action: QuickAction::UseNetwork(index),
        is_chosen: network.bond == Bond::Connected,
    });
    let list = List {
        radio: Wireless::WiFi,
        notice: wifi_notice(&shown.state),
        rows: rows.collect(),
    };
    list.draw(ui, area, &mut shown.scroll)
}

/// No documented call connects a device of any kind, so a click opens the page of Windows.
pub fn draw_bluetooth(ui: &mut QuickUi<'_, '_>, area: Rect, shown: &mut Shown) -> Result<()> {
    let nearby = &shown.state.nearby;
    let notice = bluetooth_notice(&shown.state);
    let devices = nearby.devices.found();
    let details: Vec<String> = devices
        .iter()
        .map(|device| nearby.device_words(device))
        .collect();
    let rows = devices.iter().zip(&details).map(|(device, detail)| Choice {
        name: &device.name,
        detail,
        sign: device_sign(device.kind),
        action: QuickAction::Run(Command::Open(notice.page)),
        is_chosen: device.link == Link::Connected,
    });
    let list = List {
        radio: Wireless::Bluetooth,
        notice,
        rows: rows.collect(),
    };
    list.draw(ui, area, &mut shown.scroll)
}

struct List<'a> {
    radio: Wireless,
    notice: Notice,
    rows: Vec<Choice<'a>>,
}

impl List<'_> {
    fn draw(&self, ui: &mut QuickUi<'_, '_>, area: Rect, scroll: &mut Scroll) -> Result<()> {
        let header = Rect::new(area.x, area.y, area.width, HEADER);
        draw_header(ui, header, Tile::Radio(self.radio).name())?;
        let top = header.bottom() + GAP;
        let body = Rect::new(area.x, top, area.width, area.bottom() - FOOT - GAP - top);
        match self.notice.sentence {
            Some(sentence) => self.draw_message(ui, body, sentence)?,
            None => self.draw_rows(ui, body, scroll)?,
        }
        let open = QuickAction::Run(Command::Open(self.notice.page));
        draw_foot(ui, area, (self.notice.button, open))
    }

    fn draw_rows(&self, ui: &mut QuickUi<'_, '_>, area: Rect, scroll: &mut Scroll) -> Result<()> {
        let height = self.rows.iter().map(|_| ROW + GAP).sum::<f32>() - GAP;
        ui.scrolled(area, height, scroll, |ui, content| {
            let mut places = Rows::new(content, GAP);
            for row in &self.rows {
                let place = places.row(ROW);
                draw_choice(ui, place, row)?;
                if self.radio == Wireless::WiFi {
                    // The missing bars stay visible, or a weak network is only a dot.
                    let full = signal_sign(Signal::Strong);
                    let ink = ui.theme.text.with_alpha(MISSING_BARS);
                    draw_icon(ui.canvas, full, sign_place(place), ink)?;
                }
            }
            Ok(())
        })
    }

    fn draw_message(&self, ui: &QuickUi<'_, '_>, area: Rect, sentence: &str) -> Result<()> {
        let top = area.y + (area.height - MESSAGE) / 2.0;
        let sign = Rect::new(area.x, top, area.width, MESSAGE_SIGN);
        draw_icon(
            ui.canvas,
            Tile::Radio(self.radio).icon(),
            sign,
            ui.theme.muted,
        )?;
        let words = Rect::new(
            area.x + MESSAGE_INSET,
            sign.bottom(),
            area.width - 2.0 * MESSAGE_INSET,
            MESSAGE - MESSAGE_SIGN,
        );
        let style = TextStyle {
            flow: Flow::Paragraph,
            ..TextRole::Label.style(ui.theme.text, Align::Center)
        };
        ui.canvas.text(sentence, words, &style)
    }
}
