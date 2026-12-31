//! One space in the list: its number, its windows and their place on the screen.

use ledge_core::{
    geometry,
    spaces::{SavedWindow, Space},
};
use ledge_win::{Result, canvas::Rect};

use super::view::{GAP, Shown, SpacesAction};
use crate::{
    features::placement::{AppIcons, app_of},
    ui::{Slot, TextRole, Ui, to_dip},
};

const KEY: f32 = 28.0;
const ICON: f32 = 20.0;
const EDIT: f32 = 40.0;
const MAP_WIDTH: f32 = 96.0;
const MAP_HEIGHT: f32 = 54.0;
const MAP_ALPHA: f32 = 0.22;
/// Windows on the map are placed in whole units, ten for each unit of the picture.
const MAP_AREA: geometry::Rect = geometry::Rect::new(0, 0, 960, 540);
const MAP_UNIT: f32 = 10.0;
const MAP_RADIUS: f32 = 2.0;
const MAX_ICONS: usize = 9;
const EDIT_ICON: char = '\u{E70F}';
const PAGE_ICON: char = '\u{E774}';

pub fn draw_space(
    ui: &mut Ui<'_, '_, SpacesAction>,
    row: Rect,
    (index, space): (usize, &Space),
    (shown, icons): (&Shown, &AppIcons),
) -> Result<()> {
    let edit = Rect::new(
        row.right() - EDIT,
        row.y + (row.height - EDIT) / 2.0,
        EDIT,
        EDIT,
    );
    let slot = Slot {
        area: Rect::new(row.x, row.y, row.width - EDIT - GAP, row.height),
        name: &space.name,
        action: SpacesAction::Open(index),
    };
    let area = slot.area;
    ui.choice(slot, shown.current == Some(index));
    let key = Rect::new(area.x + GAP, row.y + (row.height - KEY) / 2.0, KEY, KEY);
    if let Some(number) = space.number {
        ui.text(&u8::from(number).to_string(), key, TextRole::Title)?;
    }
    let map = Rect::new(
        area.right() - MAP_WIDTH - GAP,
        row.y + (row.height - MAP_HEIGHT) / 2.0,
        MAP_WIDTH,
        MAP_HEIGHT,
    );
    draw_map(ui, map, &space.windows);
    let texts = Rect::new(
        key.right() + GAP,
        row.y,
        map.x - key.right() - 2.0 * GAP,
        row.height,
    );
    draw_contents(ui, texts.inset(GAP), space, icons)?;
    ui.icon_button(
        Slot {
            area: edit,
            name: &format!("Edit {}", space.name),
            action: SpacesAction::Edit(index),
        },
        EDIT_ICON,
    )
}

/// The name of a space above the icons of its windows.
fn draw_contents(
    ui: &Ui<'_, '_, SpacesAction>,
    area: Rect,
    space: &Space,
    icons: &AppIcons,
) -> Result<()> {
    let line = Rect::new(area.x, area.y, area.width, area.height / 2.0);
    ui.text(&space.name, line, TextRole::Strong)?;
    let below = Rect::new(area.x, line.bottom(), area.width, area.height / 2.0);
    if space.windows.is_empty() {
        return ui.text("Empty: pick its apps and pages", below, TextRole::Caption);
    }
    let mut left = below.x;
    for window in space.windows.iter().take(MAX_ICONS) {
        draw_window_icon(
            ui,
            Rect::new(left, below.y + 4.0, ICON, ICON),
            window,
            icons,
        )?;
        left += ICON + GAP;
    }
    Ok(())
}

pub fn draw_window_icon<A>(
    ui: &Ui<'_, '_, A>,
    area: Rect,
    window: &SavedWindow,
    icons: &AppIcons,
) -> Result<()> {
    match app_of(&window.target) {
        Some(app) => icons.draw(ui, app, area),
        None => ui.icon(PAGE_ICON, area),
    }
}

/// The windows at their place on the screen of the first one.
fn draw_map(ui: &Ui<'_, '_, SpacesAction>, area: Rect, windows: &[SavedWindow]) {
    let theme = ui.theme;
    ui.canvas.fill(area, MAP_RADIUS, theme.raised);
    let screen = windows.first().map(|window| &window.placement.monitor);
    let here = windows
        .iter()
        .filter(|window| Some(&window.placement.monitor) == screen);
    for window in here {
        let place = window.placement.rect(MAP_AREA);
        let shape = Rect::new(
            area.x + to_dip(place.x, MAP_UNIT),
            area.y + to_dip(place.y, MAP_UNIT),
            to_dip(place.width, MAP_UNIT),
            to_dip(place.height, MAP_UNIT),
        );
        ui.canvas
            .fill(shape, MAP_RADIUS, theme.text.with_alpha(MAP_ALPHA));
        ui.canvas.stroke(shape, MAP_RADIUS, 1.0, theme.edge);
    }
}
