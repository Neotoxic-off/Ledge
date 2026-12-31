//! One window in the switcher.

use ledge_win::{
    Result,
    canvas::Rect,
    windows_list::{WindowInfo, WindowState},
};

use super::layout::{Card, Mark};
use crate::{
    features::placement::{AppIcons, caption, icon_source, title_of},
    ui::{Slot, TextRole, Ui},
};

const MARK: f32 = 2.0;
const LONELY_ICON: f32 = 32.0;

pub struct Shown<'a> {
    pub window: &'a WindowInfo,
    pub is_selected: bool,
    pub has_picture: bool,
}

pub fn draw_card(
    ui: &mut Ui<'_, '_, usize>,
    card: &Card,
    shown: &Shown<'_>,
    icons: &AppIcons,
) -> Result<()> {
    let caption = caption(shown.window);
    let slot = Slot {
        area: card.area,
        name: &caption,
        action: card.window,
    };
    if card.mark == Mark::Fill {
        ui.choice(slot, shown.is_selected);
    } else {
        ui.record_choice(slot, shown.is_selected);
    }
    if let Some(area) = card.picture {
        draw_picture(ui, area, shown, icons)?;
        draw_mark(ui, card, area, shown.is_selected);
    }
    if let Some((area, app)) = card.icon.zip(icon_source(shown.window)) {
        icons.draw(ui, &app, area)?;
    }
    let role = if shown.is_selected {
        TextRole::Strong
    } else {
        TextRole::Label
    };
    if let Some(app) = card.app {
        ui.text(&title_of(shown.window), card.title.unwrap_or(app), role)?;
        return ui.text(&app_line(shown.window), app, TextRole::Caption);
    }
    card.title
        .map_or(Ok(()), |title| ui.text(&caption, title, role))
}

/// Leaves the place of the live picture transparent, or shows the icon instead.
fn draw_picture(
    ui: &Ui<'_, '_, usize>,
    area: Rect,
    shown: &Shown<'_>,
    icons: &AppIcons,
) -> Result<()> {
    if shown.has_picture {
        ui.canvas.erase(area);
        return Ok(());
    }
    ui.canvas.fill(area, 0.0, ui.theme.raised);
    let Some(app) = icon_source(shown.window) else {
        return Ok(());
    };
    let middle = Rect::new(
        area.x + (area.width - LONELY_ICON) / 2.0,
        area.y + (area.height - LONELY_ICON) / 2.0,
        LONELY_ICON,
        LONELY_ICON,
    );
    icons.draw(ui, &app, middle)
}

fn draw_mark(ui: &Ui<'_, '_, usize>, card: &Card, picture: Rect, is_selected: bool) {
    let color = if is_selected {
        ui.theme.accent
    } else {
        ui.theme.edge
    };
    match card.mark {
        Mark::Fill => {}
        Mark::Outline => ui.canvas.stroke(picture, 0.0, MARK, color),
        Mark::Floor => {
            let floor = Rect::new(card.area.x, picture.bottom() + MARK, card.area.width, MARK);
            ui.canvas.fill(floor, 0.0, color);
        }
    }
}

fn app_line(window: &WindowInfo) -> String {
    let program = window.program.as_deref().and_then(|path| path.file_stem());
    let name = program.map_or_else(|| "App".into(), |stem| stem.to_string_lossy());
    match window.state {
        WindowState::Minimised => format!("{name}, minimised"),
        _ => name.into_owned(),
    }
}
