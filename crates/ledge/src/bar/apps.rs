//! The pill of the applications: those that are pinned and those that are open.

mod hop;
mod sign;

pub use hop::Hops;

use std::time::Instant;

use ledge_core::{style::Style, switch::Switch, tokens};
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Rect},
};

use super::{
    content::PillAction,
    desktops::Stretch,
    layout::{BAR_HEIGHT, EDGE_GAP, SLOT_INSET},
    pill::Feel,
};
use crate::{
    desktop::{AppState, BarApp},
    features::{PanelKind, Readout},
    ui::{Slot, TextRole, Theme, Ui, draw_icon},
};

const PADDING: f32 = 6.0;
const SLOT: f32 = 42.0;
const ICON: f32 = 28.0;
/// The icon sits a little high, to leave room for the running mark.
const ICON_TOP: f32 = 6.0;
/// The sign of Start.
const LAUNCHER_TILE: f32 = 8.0;
const LAUNCHER_GAP: f32 = 3.0;
const LAUNCHER_RADIUS: f32 = 2.5;
const MARK_TOP: f32 = 37.0;
const MARK_HEIGHT: f32 = 3.0;
const MARK_WIDTH: f32 = 4.0;
const LARGE_MARK_WIDTH: f32 = 16.0;
const MARK_GAP: f32 = 3.0;
const BADGE: Rect = Rect::new(26.0, 3.0, 14.0, 14.0);
/// Shown for a program without an icon.
const UNKNOWN_APP: char = '\u{ECAA}';
const NO_SOUND: char = '\u{E74F}';

/// How the icons stand at one instant.
#[derive(Clone, Copy)]
pub struct Moment<'a> {
    pub feel: Feel,
    pub hops: &'a Hops,
    /// The mark of the current desktop.
    pub capsule: Option<Stretch>,
    pub now: Instant,
}

#[derive(Clone, PartialEq)]
pub struct AppsPill {
    /// Whether Start comes before the apps.
    pub launcher: Switch,
    pub apps: Vec<BarApp>,
    /// Takes the place of the icon of its app.
    pub readout: Option<Readout>,
}

impl AppsPill {
    pub fn width(&self) -> f32 {
        slots_width(self.apps.len() + usize::from(self.launcher.is_on()))
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>, moment: Moment<'_>) -> Result<()> {
        let mut slots = slots();
        if self.launcher.is_on()
            && let Some(slot) = slots.next()
        {
            ui.region(Slot {
                area: slot.inset(SLOT_INSET),
                name: "Start",
                action: PillAction::TogglePanel(PanelKind::Start),
            });
            let icon = foot_of(slot, moment, 0.0);
            draw_launcher(ui.canvas, ui.theme, icon);
        }
        for ((index, app), slot) in self.apps.iter().enumerate().zip(slots) {
            let icon = foot_of(slot, moment, moment.hops.height(&app.key, moment.now));
            self.draw_app(ui, (index, app), (slot, icon))?;
        }
        Ok(())
    }

    fn draw_app(
        &self,
        ui: &mut Ui<'_, '_, PillAction>,
        (index, app): (usize, &BarApp),
        (slot, icon): (Rect, Rect),
    ) -> Result<()> {
        let (canvas, theme) = (ui.canvas, ui.theme);
        let area = slot.inset(SLOT_INSET);
        match app.state {
            // The mark is enough on glass.
            AppState::Focused if theme.style == Style::Glass => {}
            AppState::Background => {}
            AppState::Focused => canvas.fill(area, theme.control_radius, theme.raised),
            AppState::Asking(_) => {
                let ground = theme
                    .warn
                    .with_alpha(f32::from(tokens::ASKING_ALPHA) / 255.0);
                canvas.fill(area, theme.control_radius, ground);
            }
        }
        let readout = self.readout.as_ref().filter(|shown| shown.app == app.key);
        ui.record_choice(
            Slot {
                area,
                name: &(name_of(app, readout) + &sign::describe(app)),
                action: PillAction::ActivateApp(index),
            },
            app.state == AppState::Focused,
        );
        if let Some(readout) = readout {
            draw_readout(canvas, theme, readout, area)?;
        } else {
            draw_sign(canvas, theme, app, (slot, icon))?;
            sign::draw(canvas, theme, app, slot)?;
        }
        draw_marks(canvas, theme, app, slot);
        Ok(())
    }
}

/// Four tiles, of which one has the accent.
fn draw_launcher(canvas: &Canvas, theme: Theme, area: Rect) {
    let unit = area.width / ICON;
    let side = LAUNCHER_TILE * unit;
    let far = side + LAUNCHER_GAP * unit;
    let start = (area.width - far - side) / 2.0;
    let places = [(0.0, 0.0), (far, 0.0), (0.0, far), (far, far)];
    for (index, (x, y)) in places.into_iter().enumerate() {
        let tile = Rect::new(area.x + start + x, area.y + start + y, side, side);
        let color = if index == 1 { theme.accent } else { theme.text };
        canvas.fill(tile, LAUNCHER_RADIUS * unit, color);
    }
}

/// What screen readers announce.
fn name_of(app: &BarApp, readout: Option<&Readout>) -> String {
    let name = &app.name;
    match (readout.map(|shown| shown.volume), app.state) {
        (Some(Some(volume)), _) => format!("{name}, volume {}%", volume.get()),
        (Some(None), _) => format!("{name}, plays no sound"),
        (None, AppState::Asking(_)) => format!("{name}, asks for attention"),
        (None, _) if app.windows.is_empty() => format!("{name}, not running"),
        (None, _) => name.clone(),
    }
}

/// The places of the signs of a pill, from left to right.
pub fn slots() -> impl Iterator<Item = Rect> {
    std::iter::successors(Some(PADDING), |left| Some(left + SLOT))
        .map(|left| Rect::new(left, 0.0, SLOT, BAR_HEIGHT))
}

pub fn slots_width(count: usize) -> f32 {
    let last = slots().take(count).last();
    last.map_or(0.0, |slot| slot.right() + PADDING)
}

fn draw_readout(canvas: &Canvas, theme: Theme, readout: &Readout, area: Rect) -> Result<()> {
    let Some(volume) = readout.volume else {
        return draw_icon(canvas, NO_SOUND, area, theme.text);
    };
    let style = TextRole::Caption.style(theme.text, Align::Center);
    canvas.text(&format!("{}%", volume.get()), area, &style)
}

/// An icon grows from its foot under the pointer, and stands `height` above the ground.
pub fn foot_of(slot: Rect, moment: Moment<'_>, height: f32) -> Rect {
    let centre = slot.x + SLOT / 2.0;
    let edge = ICON * moment.feel.scale_at(centre);
    // A large icon has less room above it.
    let top = (ICON_TOP + ICON - edge - height).max(-EDGE_GAP);
    Rect::new(centre - edge / 2.0, top, edge, edge)
}

fn draw_sign(
    canvas: &Canvas,
    theme: Theme,
    app: &BarApp,
    (slot, icon): (Rect, Rect),
) -> Result<()> {
    match &app.icon {
        Some(image) => canvas.image(image, icon, 1.0),
        None => draw_icon(canvas, UNKNOWN_APP, icon, theme.text)?,
    }
    if matches!(app.state, AppState::Asking(_)) {
        let badge = Rect::new(slot.x + BADGE.x, BADGE.y, BADGE.width, BADGE.height);
        canvas.fill(badge, BADGE.height / 2.0, theme.warn);
        let ink = theme.background.with_alpha(1.0);
        let style = TextRole::Caption.style(ink, Align::Center);
        canvas.text("!", badge, &style)?;
    }
    Ok(())
}

/// One mark for a single window, two for several, none for a closed app.
fn draw_marks(canvas: &Canvas, theme: Theme, app: &BarApp, slot: Rect) {
    if app.windows.is_empty() {
        return;
    }
    let (width, color) = match app.state {
        AppState::Background => (MARK_WIDTH, theme.muted),
        AppState::Focused => (LARGE_MARK_WIDTH, theme.accent),
        AppState::Asking(_) => (LARGE_MARK_WIDTH, theme.warn),
    };
    let has_several = app.windows.len() > 1;
    let total = if has_several {
        width + MARK_GAP + MARK_WIDTH
    } else {
        width
    };
    let left = slot.x + (SLOT - total) / 2.0;
    let first = Rect::new(left, MARK_TOP, width, MARK_HEIGHT);
    canvas.fill(first, MARK_HEIGHT / 2.0, color);
    if has_several {
        let second = Rect::new(first.right() + MARK_GAP, MARK_TOP, MARK_WIDTH, MARK_HEIGHT);
        canvas.fill(second, MARK_HEIGHT / 2.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pill_is_as_wide_as_its_slots() {
        assert_eq!(slots_width(1), 54.0);
        assert_eq!(slots_width(4), 180.0);
    }
}
