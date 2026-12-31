//! The first page of the quick settings: wide tiles, two sliders, small tiles and a row of commands.

use ledge_win::{
    Result,
    audio::Mute,
    canvas::{Align, Color, Rect, TextStyle},
    color_theme::ColorTheme,
    radios::Wireless,
};

use super::{
    Command, QuickState, Tile,
    pages::{self, Page},
    radio_pages,
    view::QuickAction,
};
use crate::{
    features::sound::SoundState,
    panel::PanelSize,
    ui::{Rows, Scroll, Slot, TextRole, Ui, draw_icon},
};

pub type QuickUi<'frame, 'painter> = Ui<'frame, 'painter, QuickAction>;

const WIDTH: f32 = 384.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const WIDE: f32 = 62.0;
const SLIDER: f32 = 40.0;
const SMALL: f32 = 68.0;
const FOOT: f32 = 36.0;
const COLUMNS: usize = 4;
/// The right end of a wide tile, which opens its page.
const ARROW_WIDTH: f32 = 36.0;
const BADGE: f32 = 36.0;
const BADGE_LEFT: f32 = 12.0;
const TEXT_LEFT: f32 = 58.0;
const LINE: f32 = 18.0;
const LABEL: Rect = Rect::new(4.0, 40.0, 0.0, 18.0);
const SMALL_SIGN: Rect = Rect::new(0.0, 12.0, 0.0, 24.0);
const LABEL_SIZE: f32 = 11.5;
const CHEVRON: char = '\u{E76C}';
const SUN: char = '\u{E706}';
const LOUD: char = '\u{E767}';
const SILENT: char = '\u{E74F}';
const HEADPHONES: char = '\u{E7F6}';

const SMALL_TILES: [Small; 8] = [
    Small::Switch(Tile::DoNotDisturb),
    Small::Switch(Tile::NightLight),
    Small::Dark,
    Small::Switch(Tile::Airplane),
    Small::Run(Command::Snip, "Capture", '\u{E722}'),
    Small::Run(Command::ShowDesktop, "Desktop", '\u{E8FC}'),
    Small::Run(
        Command::Open("ms-settings-connectabledevices:devicediscovery"),
        "Cast",
        '\u{EC15}',
    ),
    Small::Run(
        Command::Open("ms-settings:easeofaccess"),
        "Access",
        '\u{E776}',
    ),
];

const FOOT_BUTTONS: [(QuickAction, &str, char); 3] = [
    (QuickAction::Run(Command::Lock), "Lock", '\u{E72E}'),
    (
        QuickAction::Run(Command::Open("ms-settings:")),
        "Windows settings",
        '\u{E713}',
    ),
    (QuickAction::Power, "Power", '\u{E7E8}'),
];

/// Everything that the panel tells.
#[derive(Clone, PartialEq)]
pub struct Shown {
    pub state: QuickState,
    pub sound: SoundState,
    pub page: Page,
    /// The place in the list of the page.
    pub scroll: Scroll,
}

/// A small tile: a switch, or something to do.
#[derive(Clone, Copy)]
enum Small {
    Switch(Tile),
    Dark,
    Run(Command, &'static str, char),
}

impl Small {
    const fn parts(self) -> (QuickAction, &'static str, char) {
        match self {
            Self::Switch(tile) => (QuickAction::Use(tile), tile.name(), tile.icon()),
            Self::Dark => (QuickAction::Run(Command::SwitchTheme), "Dark", '\u{E793}'),
            Self::Run(command, name, sign) => (QuickAction::Run(command), name, sign),
        }
    }

    fn is_on(self, state: &QuickState) -> bool {
        match self {
            Self::Switch(tile) => tile.is_on(state),
            Self::Dark => state.theme == Some(ColorTheme::Dark),
            Self::Run(..) => false,
        }
    }
}

impl Shown {
    /// The other pages have the size of the first one, so that the panel stays in place.
    pub fn size(&self) -> PanelSize {
        let sliders = if self.has_light() { 2.0 } else { 1.0 };
        let heights = [2.0 * WIDE, sliders * SLIDER, 2.0 * SMALL, FOOT];
        PanelSize {
            width: WIDTH,
            height: heights.iter().sum::<f32>() + (4.0 + sliders) * GAP + 2.0 * PADDING,
        }
    }

    /// Kept free until Windows answers, so that the panel does not grow while it opens.
    const fn has_light(&self) -> bool {
        self.state.brightness.is_some() || self.state.is_waiting
    }

    pub fn draw(&mut self, ui: &mut QuickUi<'_, '_>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        match self.page {
            Page::Home => self.draw_home(ui, area),
            Page::Sound => pages::draw_sound(ui, area, self),
            Page::Power => pages::draw_power(ui, area, self),
            Page::Wifi => radio_pages::draw_wifi(ui, area, self),
            Page::Bluetooth => radio_pages::draw_bluetooth(ui, area, self),
        }
    }

    fn draw_home(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let [first, second] = halves(rows.row(WIDE));
        self.draw_wide(ui, first, Tile::Radio(Wireless::WiFi))?;
        self.draw_wide(ui, second, Tile::Radio(Wireless::Bluetooth))?;
        let [third, fourth] = halves(rows.row(WIDE));
        self.draw_output(ui, third)?;
        self.draw_wide(ui, fourth, Tile::PowerMode)?;
        if let Some(light) = self.state.brightness {
            let slot = Slot {
                area: rows.row(SLIDER),
                name: "Brightness",
                action: QuickAction::Light,
            };
            let words = format!("{}%", light.percent());
            ui.signed_slider(slot, SUN, (light.value(), &words))?;
        } else if self.has_light() {
            rows.row(SLIDER);
        }
        self.draw_volume(ui, rows.row(SLIDER))?;
        for tiles in SMALL_TILES.chunks(COLUMNS) {
            let row = rows.row(SMALL);
            let width = (row.width + GAP) / 4.0;
            let lefts = std::iter::successors(Some(row.x), |left| Some(left + width));
            for (tile, left) in tiles.iter().zip(lefts) {
                let place = Rect::new(left, row.y, width - GAP, row.height);
                self.draw_small(ui, place, *tile)?;
            }
        }
        self.draw_foot(ui, rows.row(FOOT))
    }

    fn draw_wide(&self, ui: &mut QuickUi<'_, '_>, area: Rect, tile: Tile) -> Result<()> {
        let is_on = tile.is_on(&self.state);
        let words = (tile.name(), tile.state(&self.state), tile.icon());
        let open = QuickAction::OpenPage(tile);
        draw_wide(ui, area, words, (is_on, QuickAction::Use(tile), open))
    }

    /// Where the sound goes. A click opens the choice.
    fn draw_output(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        let output = self.sound.output().map_or("No device", |one| &one.name);
        let show = QuickAction::Show(Page::Sound);
        let is_on = self.sound.output().is_some();
        draw_wide(ui, area, ("Sound", output, HEADPHONES), (is_on, show, show))
    }

    fn draw_volume(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        let Some(level) = self.sound.master else {
            return ui.note("Connect a sound device", area, Align::Center);
        };
        let (sign, words, name) = match level.mute {
            Mute::Audible => {
                let percent = format!("{:.0}%", level.volume.value() * 100.0);
                (LOUD, percent, "Mute")
            }
            Mute::Muted => (SILENT, "Muted".to_owned(), "Unmute"),
        };
        let slot = Slot {
            area,
            name: "Volume",
            action: QuickAction::Volume,
        };
        ui.signed_slider(slot, sign, (level.volume.value(), &words))?;
        // After the slider: where two controls overlap, the last one gets the click.
        ui.quiet_region(Slot {
            area: Rect::new(area.x, area.y, area.height, area.height),
            name,
            action: QuickAction::Mute,
        });
        Ok(())
    }

    fn draw_small(&self, ui: &mut QuickUi<'_, '_>, area: Rect, tile: Small) -> Result<()> {
        let (action, name, sign) = tile.parts();
        let is_on = tile.is_on(&self.state);
        let ink = ui.filled_tile(Slot { area, name, action }, is_on);
        let place = Rect::new(area.x, area.y + SMALL_SIGN.y, area.width, SMALL_SIGN.height);
        draw_icon(ui.canvas, sign, place, ink)?;
        let label = Rect::new(
            area.x + LABEL.x,
            area.y + LABEL.y,
            area.width - 2.0 * LABEL.x,
            LABEL.height,
        );
        let style = TextStyle {
            size: LABEL_SIZE,
            ..TextRole::Caption.style(ink, Align::Center)
        };
        ui.canvas.text(name, label, &style)
    }

    fn draw_foot(&self, ui: &mut QuickUi<'_, '_>, area: Rect) -> Result<()> {
        ui.note(&self.state.battery_text(), area, Align::Left)?;
        let count = f32::from(u8::try_from(FOOT_BUTTONS.len()).unwrap_or(0));
        let mut left = area.right() - count * FOOT;
        // From left to right, so that Tab follows the eye.
        for (action, name, sign) in FOOT_BUTTONS {
            let slot = Slot {
                area: Rect::new(left, area.y, FOOT, area.height),
                name,
                action,
            };
            ui.icon_button(slot, sign)?;
            left += FOOT;
        }
        Ok(())
    }
}

fn halves(row: Rect) -> [Rect; 2] {
    let width = (row.width - GAP) / 2.0;
    let place = |left| Rect::new(left, row.y, width, row.height);
    [place(row.x), place(row.right() - width)]
}

/// A sign in a circle, a name with its state, and an arrow to the choices.
fn draw_wide(
    ui: &mut QuickUi<'_, '_>,
    area: Rect,
    (name, words, sign): (&str, &str, char),
    (is_on, action, open): (bool, QuickAction, QuickAction),
) -> Result<()> {
    let said = format!("{name}: {words}");
    ui.tinted(
        Slot {
            area,
            name: &said,
            action,
        },
        is_on,
    );
    let top = area.y + (area.height - BADGE) / 2.0;
    let circle = Rect::new(area.x + BADGE_LEFT, top, BADGE, BADGE);
    let (fill, ink): (Color, Color) = if is_on {
        (ui.theme.accent, ui.theme.on_accent)
    } else {
        (ui.theme.track, ui.theme.text)
    };
    ui.canvas.fill(circle, BADGE / 2.0, fill);
    draw_icon(ui.canvas, sign, circle, ink)?;
    let first = area.y + (area.height - 2.0 * LINE) / 2.0;
    let width = area.width - TEXT_LEFT - ARROW_WIDTH;
    let line = Rect::new(area.x + TEXT_LEFT, first, width, LINE);
    ui.text(name, line, TextRole::Strong)?;
    let state = Rect::new(line.x, line.bottom(), width, LINE);
    ui.note(words, state, Align::Left)?;
    let arrow = Rect::new(area.right() - ARROW_WIDTH, area.y, ARROW_WIDTH, area.height);
    let slot = Slot {
        area: arrow,
        name: &format!("{name} choices"),
        action: open,
    };
    ui.icon_button(slot, CHEVRON)
}
