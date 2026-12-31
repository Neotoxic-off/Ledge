//! The quick settings panel: tiles, sound, light and a row of commands.

use std::rc::Rc;

use ledge_core::style::Style;
use ledge_win::{
    Result,
    audio::Mute,
    brightness::Brightness,
    canvas::{Align, Rect},
};

use super::{Command, Quick, QuickState, Tile};
use crate::{
    features::sound::Channel,
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui, draw_icon},
};

const WIDTH: f32 = 400.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TILE_WIDTH: f32 = 180.0;
const ROW: f32 = 56.0;
const FOOT: f32 = 44.0;
/// The right end of a tile, which opens its page.
const PAGE_WIDTH: f32 = 40.0;
const TEXT_LEFT: f32 = 52.0;
const BADGE: f32 = 32.0;
const BADGE_LEFT: f32 = 10.0;
const LINE: f32 = 20.0;
const CHEVRON: char = '\u{E76C}';
const LIGHT_STEP: f32 = 0.05;
/// As many as the buttons.
const FOOT_WIDTHS: f32 = 6.0;
const FOOT_BUTTONS: [(QuickAction, &str, char); 6] = [
    (
        QuickAction::Run(Command::Snip),
        "Capture the screen",
        '\u{E8C6}',
    ),
    (
        QuickAction::Run(Command::ShowDesktop),
        "Show the desktop",
        '\u{E7F4}',
    ),
    (
        QuickAction::Run(Command::SwitchTheme),
        "Light or dark colours",
        '\u{E793}',
    ),
    (QuickAction::Run(Command::Lock), "Lock", '\u{E72E}'),
    (
        QuickAction::Run(Command::Open("ms-settings:")),
        "Windows settings",
        '\u{E713}',
    ),
    (QuickAction::Power, "Power", '\u{E7E8}'),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuickAction {
    Use(Tile),
    OpenPage(Tile),
    Volume,
    Light,
    Run(Command),
    /// Opens the panel with the ways to leave the PC.
    Power,
}

pub struct QuickView {
    quick: Rc<Quick>,
    state: QuickState,
}

impl QuickView {
    pub fn new(quick: Rc<Quick>) -> Self {
        quick.set_watched(true);
        Self {
            state: quick.state(),
            quick,
        }
    }

    fn use_tile(&mut self, tile: Tile) -> Response {
        if tile == Tile::DoNotDisturb {
            self.quick.toggle_quiet();
            self.state = self.quick.state();
            return Response::Redraw;
        }
        match tile.command(&self.state) {
            Some(command) => {
                self.quick.run(command);
                Response::Redraw
            }
            None => self.open(tile.page()),
        }
    }

    fn open(&self, page: &'static str) -> Response {
        self.quick.run(Command::Open(page));
        Response::Close
    }

    fn set_light(&mut self, value: f32) -> Response {
        self.quick.set_brightness(Brightness::new(value));
        self.state = self.quick.state();
        Response::Redraw
    }
}

impl View for QuickView {
    type Action = QuickAction;

    fn name(&self) -> &'static str {
        "Ledge quick settings"
    }

    fn size(&self) -> PanelSize {
        let tile_rows = Tile::ALL.chunks(2).map(|_| ROW + GAP);
        // Kept free until Windows answers, so that the panel does not grow while it opens.
        let has_light = self.state.brightness.is_some() || self.state.is_waiting;
        let light = has_light.then_some(ROW + GAP);
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + tile_rows.chain(light).sum::<f32>() + ROW + GAP + FOOT,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, QuickAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        for pair in Tile::ALL.chunks(2) {
            let row = rows.row(ROW);
            let lefts = [row.x, row.right() - TILE_WIDTH];
            for (&tile, left) in pair.iter().zip(lefts) {
                let area = Rect::new(left, row.y, TILE_WIDTH, row.height);
                draw_tile(ui, tile, area, &self.state)?;
            }
        }
        self.draw_volume(ui, rows.row(ROW))?;
        if let Some(light) = self.state.brightness {
            let slot = Slot {
                area: rows.row(ROW),
                name: "Brightness",
                action: QuickAction::Light,
            };
            ui.slider(slot, light.value(), &format!("{}%", light.percent()))?;
        }
        draw_foot(ui, rows.row(FOOT), &self.state)
    }

    fn act(&mut self, action: QuickAction, gesture: Gesture) -> Response {
        let sound = &self.quick.sound;
        match (action, gesture) {
            (QuickAction::Use(tile), Gesture::Click) => self.use_tile(tile),
            (QuickAction::OpenPage(tile), Gesture::Click)
            | (QuickAction::Use(tile), Gesture::RightClick) => self.open(tile.page()),
            (QuickAction::Volume, Gesture::Slide(value)) => {
                sound.set_volume(Channel::Master, value);
                Response::Redraw
            }
            (QuickAction::Volume, Gesture::Step(steps)) => {
                sound.turn(Channel::Master, steps);
                Response::Redraw
            }
            (QuickAction::Light, Gesture::Slide(value)) => self.set_light(value),
            (QuickAction::Light, Gesture::Step(steps)) => {
                let light = self.state.brightness.map_or(0.0, Brightness::value);
                self.set_light(light + steps * LIGHT_STEP)
            }
            // The panel stays: the user sees the change, and may want to go back.
            (QuickAction::Run(Command::SwitchTheme), Gesture::Click) => {
                self.quick.run(Command::SwitchTheme);
                Response::Redraw
            }
            (QuickAction::Run(command), Gesture::Click) => {
                self.quick.run(command);
                Response::Close
            }
            (QuickAction::Power, Gesture::Click) => {
                self.quick.open_power();
                Response::Close
            }
            _ => Response::Ignored,
        }
    }

    /// The volume can change too, and drawing again costs little.
    fn refresh(&mut self) -> bool {
        self.state = self.quick.state();
        true
    }
}

impl QuickView {
    fn draw_volume(&self, ui: &mut Ui<'_, '_, QuickAction>, area: Rect) -> Result<()> {
        let Some(level) = self.quick.sound.state().master else {
            return ui.note("Connect a sound device", area, Align::Left);
        };
        let shown = match level.mute {
            Mute::Audible => format!("{:.0}%", level.volume.value() * 100.0),
            Mute::Muted => "Muted".to_owned(),
        };
        let slot = Slot {
            area,
            name: "Volume",
            action: QuickAction::Volume,
        };
        ui.slider(slot, level.volume.value(), &shown)
    }
}

impl Drop for QuickView {
    fn drop(&mut self) {
        self.quick.set_watched(false);
    }
}

fn draw_tile(
    ui: &mut Ui<'_, '_, QuickAction>,
    tile: Tile,
    area: Rect,
    state: &QuickState,
) -> Result<()> {
    let words = tile.state(state);
    let is_on = tile.is_on(state);
    let name = format!("{}: {words}", tile.name());
    let slot = Slot {
        area,
        name: &name,
        action: QuickAction::Use(tile),
    };
    if ui.theme.style == Style::Glass {
        ui.canvas
            .fill(area, ui.theme.control_radius, ui.theme.raised);
        ui.record_choice(slot, is_on);
        draw_badge(ui, tile, area, is_on)?;
    } else {
        ui.choice(slot, is_on);
        ui.icon(
            tile.icon(),
            Rect::new(area.x, area.y, TEXT_LEFT, area.height),
        )?;
    }
    let top = area.y + (area.height - 2.0 * LINE) / 2.0;
    let width = area.width - TEXT_LEFT - PAGE_WIDTH;
    let line = Rect::new(area.x + TEXT_LEFT, top, width, LINE);
    ui.text(tile.name(), line, TextRole::Strong)?;
    ui.note(
        words,
        Rect::new(line.x, line.bottom(), width, LINE),
        Align::Left,
    )?;
    // After the tile: where two controls overlap, the last one gets the click.
    let page = Slot {
        area: Rect::new(area.right() - PAGE_WIDTH, area.y, PAGE_WIDTH, area.height),
        name: &format!("{} settings", tile.name()),
        action: QuickAction::OpenPage(tile),
    };
    ui.icon_button(page, CHEVRON)
}

/// The sign of a tile in a circle, which the accent fills when the tile is on.
fn draw_badge(ui: &Ui<'_, '_, QuickAction>, tile: Tile, area: Rect, is_on: bool) -> Result<()> {
    let top = area.y + (area.height - BADGE) / 2.0;
    let circle = Rect::new(area.x + BADGE_LEFT, top, BADGE, BADGE);
    let (fill, ink) = if is_on {
        (ui.theme.accent, ui.theme.on_accent)
    } else {
        (ui.theme.track, ui.theme.text)
    };
    ui.canvas.fill(circle, BADGE / 2.0, fill);
    draw_icon(ui.canvas, tile.icon(), circle, ink)
}

fn draw_foot(ui: &mut Ui<'_, '_, QuickAction>, area: Rect, state: &QuickState) -> Result<()> {
    ui.note(&state.battery_text(), area, Align::Left)?;
    // Without a battery there is nothing to say: the buttons have the whole line.
    let step = if state.battery.is_some() {
        FOOT
    } else {
        area.width / FOOT_WIDTHS
    };
    let lefts = std::iter::successors(Some(area.right() - step), |left| Some(left - step));
    // From left to right, so that Tab follows the eye.
    let places: Vec<f32> = lefts.take(FOOT_BUTTONS.len()).collect();
    for ((action, name, icon), &left) in FOOT_BUTTONS.into_iter().zip(places.iter().rev()) {
        let slot = Slot {
            area: Rect::new(left, area.y, step, area.height),
            name,
            action,
        };
        ui.icon_button(slot, icon)?;
    }
    Ok(())
}
