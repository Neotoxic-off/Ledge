//! The icons of the tools of Ledge: small drawings on coloured tiles, sharp at every size.

use jiff::ZonedDateTime;
use ledge_core::settings::Panel;
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Rect, TextStyle, Weight},
};

use super::TextRole;

/// The drawings are made on a square of this side.
const GRID: f32 = 32.0;
const RADIUS: f32 = 7.5;
/// The light on the edge of a tile, from its top to its bottom.
const RIM: [(f32, f32); 3] = [(0.0, 0.45), (0.5, 0.08), (1.0, 0.0)];
const SIGN: f32 = 17.0;

const PAPER: (Color, Color) = (rgb(0xFF, 0xFF, 0xFF), rgb(0xE4, 0xE7, 0xEC));
const NIGHT: (Color, Color) = (rgb(0x3A, 0x3D, 0x45), rgb(0x1B, 0x1D, 0x22));
const STEEL: (Color, Color) = (rgb(0x9A, 0xA1, 0xAD), rgb(0x5C, 0x63, 0x70));
const INK: Color = rgb(0x1D, 0x1F, 0x24);
const PENCIL: Color = rgb(0xB4, 0xBA, 0xC4);
const RED: Color = rgb(0xF2, 0x4B, 0x45);
const ORANGE: Color = rgb(0xFF, 0x9A, 0x2E);
const AMBER: Color = rgb(0xFF, 0xC5, 0x33);

const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::from_rgb(red, green, blue)
}

/// A square of the screen seen as a grid of 32 units.
struct Tile<'a, 'painter> {
    canvas: &'a Canvas<'painter>,
    area: Rect,
}

/// What a page of the settings is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileSign {
    General,
    Bar,
    Tools,
    Windows,
    Features,
    Shortcuts,
}

/// Draws the icon of a page.
pub fn draw_sign_tile(canvas: &Canvas<'_>, sign: TileSign, area: Rect) -> Result<()> {
    let tile = Tile { canvas, area };
    let (ground, glyph) = match sign {
        TileSign::General => (STEEL, '\u{E713}'),
        TileSign::Bar => (ground_of(Panel::Start), '\u{E90E}'),
        TileSign::Tools => ((rgb(0xFF, 0xB8, 0x4D), rgb(0xF0, 0x82, 0x1E)), '\u{E8F1}'),
        TileSign::Windows => (ground_of(Panel::Tiling), '\u{E737}'),
        TileSign::Features => (ground_of(Panel::Music), '\u{E735}'),
        TileSign::Shortcuts => (NIGHT, '\u{E765}'),
    };
    tile.ground(ground)?;
    tile.sign(glyph)?;
    tile.rim()
}

/// Draws the icon of a tool. The calendar shows the day.
pub fn draw_tile(canvas: &Canvas<'_>, panel: Panel, area: Rect) -> Result<()> {
    let tile = Tile { canvas, area };
    tile.ground(ground_of(panel))?;
    match panel {
        Panel::Notes => tile.notes(),
        Panel::Calendar => tile.calendar(&ZonedDateTime::now())?,
        Panel::YourDay => tile.day(),
        Panel::Timer => tile.timer(),
        Panel::Calculator => tile.calculator(),
        Panel::Mail => tile.mail(),
        Panel::Spaces => tile.spaces(),
        Panel::Tiling => tile.tiling(),
        Panel::AiUsage => tile.usage(),
        Panel::Start => tile.start(),
        _ => tile.sign(sign_of(panel))?,
    }
    tile.rim()
}

/// The colours of a tile, at its top and at its bottom.
const fn ground_of(panel: Panel) -> (Color, Color) {
    match panel {
        Panel::Notes | Panel::Calendar => PAPER,
        Panel::Calculator | Panel::Timer => NIGHT,
        Panel::YourDay => (rgb(0x4F, 0xB3, 0xFF), rgb(0x1F, 0x6F, 0xE5)),
        Panel::Mail => (rgb(0x45, 0xB5, 0xFF), rgb(0x12, 0x73, 0xEB)),
        Panel::Spaces | Panel::Start => (rgb(0x8B, 0x7B, 0xFF), rgb(0x5A, 0x43, 0xE0)),
        Panel::Tiling => (rgb(0x32, 0xD3, 0xC0), rgb(0x0C, 0x94, 0x95)),
        Panel::AiUsage => (rgb(0xD2, 0x7B, 0xFF), rgb(0x8A, 0x38, 0xDB)),
        Panel::Music => (rgb(0xFF, 0x6B, 0x8E), rgb(0xEB, 0x2A, 0x58)),
        Panel::Phone | Panel::Call => (rgb(0x5F, 0xDF, 0x74), rgb(0x1F, 0xAE, 0x45)),
        Panel::Downloads | Panel::Updates => (rgb(0x3C, 0xC6, 0xF5), rgb(0x0E, 0x86, 0xCB)),
        Panel::Look => (rgb(0xFF, 0xA8, 0x55), rgb(0xEE, 0x4F, 0x7C)),
        _ => STEEL,
    }
}

const fn sign_of(panel: Panel) -> char {
    match panel {
        Panel::Music => '\u{E8D6}',
        Panel::Phone => '\u{E8EA}',
        Panel::Call => '\u{E717}',
        Panel::Downloads => '\u{E896}',
        Panel::Updates => '\u{E895}',
        Panel::Look => '\u{E790}',
        _ => '\u{E713}',
    }
}

impl Tile<'_, '_> {
    /// How many device-independent pixels one unit takes.
    fn unit(&self) -> f32 {
        self.area.width / GRID
    }

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.unit().mul_add(x, self.area.x),
            self.unit().mul_add(y, self.area.y),
        )
    }

    fn part(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        let (left, top) = self.at(x, y);
        Rect::new(left, top, width * self.unit(), height * self.unit())
    }

    fn block(&self, (x, y, width, height): (f32, f32, f32, f32), radius: f32, color: Color) {
        let area = self.part(x, y, width, height);
        self.canvas.fill(area, radius * self.unit(), color);
    }

    fn disc(&self, (x, y): (f32, f32), radius: f32, color: Color) {
        let side = 2.0 * radius;
        self.block((x - radius, y - radius, side, side), radius, color);
    }

    fn stroke(&self, from: (f32, f32), to: (f32, f32), (width, color): (f32, Color)) {
        let (start, end) = (self.at(from.0, from.1), self.at(to.0, to.1));
        self.canvas.line(start, end, width * self.unit(), color);
    }

    fn ground(&self, (top, bottom): (Color, Color)) -> Result<()> {
        let stops = [(0.0, top), (1.0, bottom)];
        self.canvas.shade(self.area, RADIUS * self.unit(), &stops)
    }

    fn rim(&self) -> Result<()> {
        let light = RIM.map(|(place, alpha)| (place, Color::WHITE.with_alpha(alpha)));
        let radius = RADIUS * self.unit();
        self.canvas.shaded_stroke(self.area, radius, 1.0, &light)
    }

    fn sign(&self, glyph: char) -> Result<()> {
        let style = TextStyle {
            size: SIGN * self.unit(),
            ..TextRole::Icon.style(Color::WHITE, Align::Center)
        };
        let mut text = [0; 4];
        self.canvas
            .text(glyph.encode_utf8(&mut text), self.area, &style)
    }

    /// A sheet under a coloured band.
    fn notes(&self) {
        self.canvas.clipped(self.part(0.0, 0.0, GRID, 9.0), |_| {
            self.block((0.0, 0.0, GRID, 20.0), RADIUS, AMBER);
        });
        for (top, width) in [(14.0, 20.0), (19.0, 20.0), (24.0, 12.0)] {
            self.block((6.0, top, width, 2.0), 1.0, PENCIL);
        }
    }

    /// The day of the month under the day of the week.
    fn calendar(&self, today: &ZonedDateTime) -> Result<()> {
        let style = |size: f32, color| TextStyle {
            size: size * self.unit(),
            weight: Weight::Semibold,
            ..TextRole::Strong.style(color, Align::Center)
        };
        let weekday = today.strftime("%a").to_string();
        let above = self.part(0.0, 3.0, GRID, 9.0);
        self.canvas.text(&weekday, above, &style(8.0, RED))?;
        let below = self.part(0.0, 10.0, GRID, 20.0);
        self.canvas
            .text(&today.day().to_string(), below, &style(17.0, INK))
    }

    /// The sun above the line of the horizon.
    fn day(&self) {
        self.disc((16.0, 14.0), 6.5, AMBER);
        self.block((6.0, 22.0, 20.0, 2.0), 1.0, Color::WHITE);
        let faint = Color::WHITE.with_alpha(0.6);
        self.block((10.0, 26.0, 12.0, 1.6), 0.8, faint);
    }

    fn timer(&self) {
        self.disc((16.0, 16.0), 11.5, Color::WHITE);
        let tick = (1.4, PENCIL);
        self.stroke((16.0, 6.5), (16.0, 9.0), tick);
        self.stroke((16.0, 23.0), (16.0, 25.5), tick);
        self.stroke((6.5, 16.0), (9.0, 16.0), tick);
        self.stroke((23.0, 16.0), (25.5, 16.0), tick);
        self.stroke((16.0, 16.0), (16.0, 9.5), (2.0, INK));
        self.stroke((16.0, 16.0), (21.0, 19.0), (2.0, ORANGE));
        self.disc((16.0, 16.0), 1.8, INK);
    }

    /// A screen and three rows of keys.
    fn calculator(&self) {
        self.block((6.0, 5.5, 20.0, 5.5), 1.8, PENCIL);
        for top in [16.0, 21.0, 26.0] {
            for (left, color) in [
                (8.5, Color::WHITE),
                (13.5, Color::WHITE),
                (18.5, Color::WHITE),
                (23.5, ORANGE),
            ] {
                self.disc((left, top - 0.5), 1.8, color);
            }
        }
    }

    /// A closed envelope.
    fn mail(&self) {
        self.block((5.5, 8.5, 21.0, 15.0), 3.0, Color::WHITE);
        let fold = (1.7, ground_of(Panel::Mail).1);
        self.stroke((7.0, 10.5), (16.0, 17.5), fold);
        self.stroke((16.0, 17.5), (25.0, 10.5), fold);
    }

    /// Two groups of windows, one in front of the other.
    fn spaces(&self) {
        let faint = Color::WHITE.with_alpha(0.45);
        self.block((11.0, 7.0, 15.0, 11.0), 2.5, faint);
        self.block((6.0, 13.0, 16.0, 12.0), 2.5, Color::WHITE);
    }

    /// Windows that share the screen in a spiral.
    fn tiling(&self) {
        self.block((6.0, 7.0, 9.5, 18.0), 2.0, Color::WHITE);
        let second = Color::WHITE.with_alpha(0.8);
        self.block((17.0, 7.0, 9.0, 8.2), 2.0, second);
        let third = Color::WHITE.with_alpha(0.55);
        self.block((17.0, 16.8, 9.0, 8.2), 2.0, third);
    }

    fn usage(&self) {
        for (left, height) in [(8.0, 8.0), (14.0, 16.0), (20.0, 12.0)] {
            self.block((left, 24.0 - height, 4.0, height), 1.5, Color::WHITE);
        }
    }

    /// A grid of apps.
    fn start(&self) {
        for y in [9.5, 16.0, 22.5] {
            for x in [9.5, 16.0, 22.5] {
                self.disc((x, y), 2.0, Color::WHITE);
            }
        }
    }
}
