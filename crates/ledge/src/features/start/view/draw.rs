//! How the Start panel is drawn.

use ledge_core::{accent::Accent, style::Scheme};
use ledge_win::Result;
use ledge_win::canvas::{Align, Rect, TextStyle};

use super::super::target::Target;
use super::{GAP, StartAction, StartView};
use crate::features::PanelKind;
use crate::ui::{Slot, TextRole, Ui, color};

const BEST: f32 = 64.0;
const ROW: f32 = 44.0;
const GROUP: f32 = 96.0;
const ICON: f32 = 24.0;
const LARGE_ICON: f32 = 48.0;
const DETAIL: f32 = 260.0;
/// Width and height.
const CELL: (f32, f32) = (98.0, 88.0);
const SECTION: f32 = 12.0;
const TILE_RADIUS: f32 = 12.0;
const TOOL_SIGN: f32 = 22.0;
pub const COLUMNS: usize = 7;

impl StartView {
    pub(super) fn draw_results(&self, ui: &mut Ui<'_, '_, StartAction>, area: Rect) -> Result<()> {
        if self.results.is_empty() {
            let row = Rect::new(area.x, area.bottom() - ROW, area.width, ROW);
            return ui.text("Nothing found. Try fewer letters.", row, TextRole::Label);
        }
        let mut bottom = area.bottom();
        let mut group = "";
        for (index, target) in self.results.iter().enumerate() {
            let height = if index == 0 { BEST } else { ROW };
            bottom -= height;
            let line = Rect::new(area.x, bottom, area.width, height);
            if target.group() != group {
                group = target.group();
                ui.note(group, line, Align::Left)?;
            }
            let row = Rect::new(line.x + GROUP, line.y, line.width - GROUP, height);
            let is_selected = index == self.selected;
            self.draw_target(ui, target, (row, StartAction::Result(index)), is_selected)?;
        }
        Ok(())
    }

    fn draw_target(
        &self,
        ui: &mut Ui<'_, '_, StartAction>,
        target: &Target,
        (row, action): (Rect, StartAction),
        is_selected: bool,
    ) -> Result<()> {
        let name = target.name();
        ui.quiet_choice(
            Slot {
                area: row,
                name: &name,
                action,
            },
            is_selected,
        );
        let icon = Rect::new(row.x + GAP, row.y + (row.height - ICON) / 2.0, ICON, ICON);
        self.draw_icon(ui, target, icon)?;
        let left = icon.right() + GAP;
        let detail = target.detail();
        let reserved = if detail.is_empty() { 0.0 } else { DETAIL };
        let text = Rect::new(left, row.y, row.right() - left - GAP - reserved, row.height);
        let role = if row.height > ROW {
            TextRole::Title
        } else {
            TextRole::Body
        };
        ui.text(&name, text, role)?;
        let place = Rect::new(text.right(), row.y, reserved, row.height);
        ui.note(&detail, place, Align::Right)
    }

    fn draw_icon(&self, ui: &Ui<'_, '_, StartAction>, target: &Target, area: Rect) -> Result<()> {
        match self.start.icon(ui.canvas, target) {
            Some(image) => {
                ui.canvas.image(&image, area, 1.0);
                Ok(())
            }
            None => ui.icon(glyph_of(target), area),
        }
    }

    /// The height of what is there before the user types.
    pub(super) fn home_height(&self) -> f32 {
        let (pinned, tools) = (self.start.pinned().len(), self.start.main_tools().len());
        let apps = if pinned == 0 {
            ROW
        } else {
            grid_height(pinned)
        };
        apps + SECTION + grid_height(tools)
    }

    /// The pinned apps, then the panels of Ledge.
    pub(super) fn draw_home(&self, ui: &mut Ui<'_, '_, StartAction>, area: Rect) -> Result<()> {
        let pinned = self.start.pinned();
        let mut top = area.y;
        if pinned.is_empty() {
            let line = Rect::new(area.x, top, area.width, ROW);
            ui.note(
                "Type the name of an app, then choose Pin.",
                line,
                Align::Left,
            )?;
            top += ROW;
        } else {
            for ((index, app), cell) in pinned.iter().enumerate().zip(cells(area, top)) {
                self.draw_cell(ui, (app, StartAction::Pinned(index)), cell)?;
            }
            top += grid_height(pinned.len());
        }
        let tools = self.start.main_tools().into_iter();
        for (tool, cell) in tools.zip(cells(area, top + SECTION)) {
            self.draw_cell(ui, (&Target::Tool(tool), StartAction::Tool(tool)), cell)?;
        }
        Ok(())
    }

    fn draw_cell(
        &self,
        ui: &mut Ui<'_, '_, StartAction>,
        (target, action): (&Target, StartAction),
        cell: Rect,
    ) -> Result<()> {
        let name = target.name();
        ui.region(Slot {
            area: cell,
            name: &name,
            action,
        });
        let left = cell.x + (cell.width - LARGE_ICON) / 2.0;
        let icon = Rect::new(left, cell.y + GAP, LARGE_ICON, LARGE_ICON);
        if let Target::Tool(panel) = target {
            draw_tool(ui, *panel, icon)?;
        } else {
            self.draw_icon(ui, target, icon)?;
        }
        let top = icon.bottom() + 2.0;
        let label = Rect::new(cell.x + 2.0, top, cell.width - 4.0, cell.bottom() - top);
        ui.note(&name, label, Align::Center)
    }
}

/// The places of a grid, line by line.
fn cells(area: Rect, top: f32) -> impl Iterator<Item = Rect> {
    let lines = std::iter::successors(Some(top), |line| Some(line + CELL.1));
    lines.flat_map(move |line| {
        let columns = std::iter::successors(Some(area.x), |left| Some(left + CELL.0));
        columns
            .take(COLUMNS)
            .map(move |left| Rect::new(left, line, CELL.0, CELL.1))
    })
}

fn grid_height(count: usize) -> f32 {
    std::iter::repeat_n(CELL.1, count.div_ceil(COLUMNS)).sum()
}

/// A panel of Ledge looks like an app: its sign on a tile.
fn draw_tool(ui: &Ui<'_, '_, StartAction>, panel: PanelKind, tile: Rect) -> Result<()> {
    let (fill, ink) = tool_color(panel).map_or((ui.theme.raised, ui.theme.text), |accent| {
        let scheme = Scheme::Dark;
        (color(accent.color(scheme)), color(Accent::ink(scheme)))
    });
    ui.canvas.fill(tile, TILE_RADIUS, fill);
    let style = TextStyle {
        size: TOOL_SIGN,
        ..TextRole::Icon.style(ink, Align::Center)
    };
    let mut sign = [0; 4];
    ui.canvas
        .text(tool_glyph(panel).encode_utf8(&mut sign), tile, &style)
}

const fn glyph_of(target: &Target) -> char {
    match target {
        Target::App(_) => '\u{ECAA}',
        Target::Page(_) => '\u{E713}',
        Target::File(_) => '\u{E8A5}',
        Target::Tool(panel) => tool_glyph(*panel),
        Target::Sum(_) => '\u{E8EF}',
    }
}

const fn tool_glyph(panel: PanelKind) -> char {
    match panel {
        PanelKind::Notes => '\u{E70B}',
        PanelKind::Calendar => '\u{E787}',
        PanelKind::YourDay => '\u{E706}',
        PanelKind::Timer => '\u{E916}',
        PanelKind::Calculator => '\u{E8EF}',
        PanelKind::Sound => '\u{E767}',
        PanelKind::Music => '\u{E8D6}',
        PanelKind::Downloads => '\u{E896}',
        PanelKind::Spaces => '\u{E7C4}',
        PanelKind::Tiling => '\u{F0E2}',
        PanelKind::Updates => '\u{E895}',
        PanelKind::Look => '\u{E790}',
        PanelKind::AiUsage => '\u{E9D9}',
        PanelKind::Mail => '\u{E715}',
        PanelKind::Phone => '\u{E8EA}',
        PanelKind::Notifications => '\u{EA8F}',
        PanelKind::Power => '\u{E7E8}',
        PanelKind::Session => '\u{E777}',
        _ => '\u{E713}',
    }
}

/// A colour of its own, so that a tool is found before its name is read.
const fn tool_color(panel: PanelKind) -> Option<Accent> {
    match panel {
        PanelKind::Notes => Some(Accent::Amber),
        PanelKind::Calendar => Some(Accent::Coral),
        PanelKind::YourDay => Some(Accent::Rose),
        PanelKind::Timer => Some(Accent::Teal),
        PanelKind::Music => Some(Accent::Iris),
        PanelKind::Downloads => Some(Accent::Azure),
        PanelKind::Calculator => Some(Accent::Moss),
        _ => None,
    }
}
