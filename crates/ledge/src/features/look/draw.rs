//! The rows of the look panel.

use ledge_core::{
    accent::Accent,
    settings::{Look, Opacity, Panel},
    spring::Motion,
    style::{GalleryStyle, Style},
};
use ledge_win::{Result, canvas::Rect};

use super::view::{LookAction, opacity_fraction};
use crate::ui::{Rows, Slot, TextRole, Theme, Ui};

pub const GAP: f32 = 2.0;
pub const STYLE_ROW: f32 = 42.0;
const SWATCH: f32 = 32.0;
const SECTION: f32 = 10.0;
const LABEL_INSET: f32 = 10.0;
const SAMPLE_WIDTH: f32 = 96.0;
/// How full the sample slider of each style is.
const SAMPLE_VALUE: f32 = 0.62;
const SAMPLE_TRACK: f32 = 4.0;
const BUTTON: f32 = 36.0;
const PREVIOUS_ICON: char = '\u{E76B}';
const NEXT_ICON: char = '\u{E76C}';

type LookUi<'a, 'b> = Ui<'a, 'b, LookAction>;

/// What the styles below are for: everything, or one panel.
pub fn draw_target(ui: &mut LookUi<'_, '_>, row: Rect, target: Option<Panel>) -> Result<()> {
    let label = Rect::new(row.x, row.y, row.width - 2.0 * BUTTON, row.height);
    let aim = target.map_or("Everywhere", Panel::label);
    ui.text(&format!("Style: {aim}"), label, TextRole::Strong)?;
    let mut left = label.right();
    for (name, glyph, action) in [
        ("Previous panel", PREVIOUS_ICON, LookAction::PreviousTarget),
        ("Next panel", NEXT_ICON, LookAction::NextTarget),
    ] {
        let area = Rect::new(left, row.y, BUTTON, row.height);
        ui.icon_button(Slot { area, name, action }, glyph)?;
        left += BUTTON;
    }
    Ok(())
}

pub fn draw_picture(ui: &mut LookUi<'_, '_>, row: Rect, has_picture: bool) -> Result<()> {
    if !has_picture {
        return ui.button(Slot {
            area: row,
            name: "Put a picture behind the panels",
            action: LookAction::ChoosePicture,
        });
    }
    let [left, right] = halves(row);
    ui.button(Slot {
        area: left,
        name: "Other picture",
        action: LookAction::ChoosePicture,
    })?;
    ui.button(Slot {
        area: right,
        name: "No picture",
        action: LookAction::RemovePicture,
    })
}

/// The styles of the gallery, one row each.
pub fn draw_gallery(
    ui: &mut LookUi<'_, '_>,
    area: Rect,
    styles: &[GalleryStyle],
    look: &Look,
) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    for (index, style) in styles.iter().enumerate() {
        let is_selected = look.gallery_style.as_ref() == Some(style);
        let slot = Slot {
            area: rows.row(STYLE_ROW),
            name: style.name(),
            action: LookAction::Gallery(index),
        };
        let shown = Look {
            gallery_style: Some(style.clone()),
            ..look.clone()
        };
        draw_style(ui, slot, is_selected, Theme::new(&shown, None))?;
    }
    Ok(())
}

pub fn halves(row: Rect) -> [Rect; 2] {
    let width = (row.width - SECTION) / 2.0;
    [row.x, row.x + width + SECTION].map(|left| Rect::new(left, row.y, width, row.height))
}

/// `None` when a style of the gallery is in use.
fn selected_style(look: &Look, target: Option<Panel>) -> Option<Style> {
    let own = target.and_then(|panel| look.panel_styles.get(&panel).copied());
    own.or_else(|| look.gallery_style.is_none().then_some(look.style))
}

fn draw_style(
    ui: &mut LookUi<'_, '_>,
    slot: Slot<'_, LookAction>,
    is_selected: bool,
    theme: Theme,
) -> Result<()> {
    let (name, label) = (slot.name, slot.area.inset(LABEL_INSET));
    ui.choice(slot, is_selected);
    ui.text(name, label, TextRole::Label)?;
    let left = label.right() - SAMPLE_WIDTH;
    draw_sample(
        ui,
        Rect::new(left, label.y, SAMPLE_WIDTH, label.height),
        theme,
    );
    Ok(())
}

/// One row per style: its name, and its own slider drawn with its own colours.
pub fn draw_styles(
    ui: &mut LookUi<'_, '_>,
    area: Rect,
    look: &Look,
    target: Option<Panel>,
) -> Result<()> {
    let selected = selected_style(look, target);
    let mut rows = Rows::new(area, GAP);
    for &style in Style::ALL {
        let slot = Slot {
            area: rows.row(STYLE_ROW),
            name: style.label(),
            action: LookAction::Style(style),
        };
        let shown = Look {
            style,
            gallery_style: None,
            ..look.clone()
        };
        draw_style(ui, slot, selected == Some(style), Theme::new(&shown, None))?;
    }
    Ok(())
}

fn draw_sample(ui: &LookUi<'_, '_>, area: Rect, theme: Theme) {
    let radius = theme.control_radius.min(area.height / 2.0);
    ui.canvas.fill(area, radius, theme.background);
    ui.canvas.stroke(area, radius, 1.0, ui.theme.border);
    let track = Rect::new(
        area.x + SECTION,
        area.y + (area.height - SAMPLE_TRACK) / 2.0,
        area.width - 2.0 * SECTION,
        SAMPLE_TRACK,
    );
    ui.canvas.fill(track, 0.0, theme.raised);
    let filled = Rect::new(track.x, track.y, track.width * SAMPLE_VALUE, track.height);
    ui.canvas.fill(filled, 0.0, theme.accent);
}

pub fn draw_accents(ui: &mut LookUi<'_, '_>, area: Rect, look: &Look) {
    let mut left = area.x;
    let gap = (area.width - 8.0 * SWATCH) / 7.0;
    for &accent in Accent::ALL {
        let place = Rect::new(left, area.y, SWATCH, SWATCH);
        left += SWATCH + gap;
        let shown = Look {
            accent,
            ..look.clone()
        };
        let is_selected = look.accent == accent;
        ui.record_choice(
            Slot {
                area: place,
                name: accent.label(),
                action: LookAction::Accent(accent),
            },
            is_selected,
        );
        // The selected one is larger: colour is not the only sign.
        let margin = if is_selected { 3.0 } else { 8.0 };
        let theme = Theme::new(&shown, None);
        ui.canvas.fill(
            place.inset(margin),
            theme.control_radius / 2.0,
            theme.accent,
        );
    }
}

pub fn draw_motions(ui: &mut LookUi<'_, '_>, area: Rect, current: Motion) -> Result<()> {
    let width = (area.width - 2.0 * GAP) / 3.0;
    let mut left = area.x;
    for &motion in Motion::ALL {
        let place = Rect::new(left, area.y, width, area.height);
        left += width + GAP;
        let slot = Slot {
            area: place,
            name: motion.label(),
            action: LookAction::Motion(motion),
        };
        ui.segment(slot, motion == current)?;
    }
    Ok(())
}

pub fn draw_opacity(ui: &mut LookUi<'_, '_>, row: Rect, opacity: Opacity) -> Result<()> {
    let slot = Slot {
        area: row,
        name: "Opacity of the panels",
        action: LookAction::Opacity,
    };
    let shown = format!("{}%", opacity.percent());
    ui.slider(slot, opacity_fraction(opacity), &shown)
}
