//! The pill of the virtual desktops: a dot for each one, and a capsule on the current one.

mod capsule;

pub use capsule::{Capsule, Stretch};

use ledge_win::{
    Result,
    canvas::{Align, Rect, TextStyle},
    virtual_desktops::DesktopId,
};

use super::{apps::Moment, content::PillAction, layout::BAR_HEIGHT};
use crate::ui::{Slot, TextRole, Ui};

const PADDING: f32 = 4.0;
/// Wide enough for the capsule: the dots stay in place when the current desktop changes.
const SLOT: f32 = 26.0;
const SLOT_INSET: f32 = 4.0;
const DOT: f32 = 8.0;
const DOT_TOP: f32 = (BAR_HEIGHT - DOT) / 2.0;
const DOT_ALPHA: f32 = 0.35;
const CAPSULE: f32 = 22.0;
const PLUS: char = '\u{E710}';
const PLUS_SIZE: f32 = 12.0;

/// What the user does with the pill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DesktopAction {
    GoTo(DesktopId),
    CloseCurrent,
    /// The wheel turned; positive steps go up, to the previous desktops.
    Turn(f32),
    Add,
    OpenTaskView,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesktopDot {
    pub id: DesktopId,
    /// The one that the user chose, or its number.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesktopsPill {
    pub dots: Vec<DesktopDot>,
    pub current: Option<usize>,
}

impl DesktopsPill {
    /// The room of the last control is always there, so that nothing moves when it shows.
    pub fn width(&self) -> f32 {
        let last = slots().nth(self.dots.len());
        last.map_or(0.0, |slot| slot.right() + PADDING)
    }

    /// Where the left side of the capsule rests.
    pub fn mark(&self) -> Option<f32> {
        let slot = slots().nth(self.current?)?;
        Some(slot.x + (SLOT - CAPSULE) / 2.0)
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>, moment: Moment<'_>) -> Result<()> {
        let dot_color = ui.theme.text.with_alpha(DOT_ALPHA);
        for (index, (slot, dot)) in slots().zip(&self.dots).enumerate() {
            let is_current = self.current == Some(index);
            let control = Slot {
                area: slot,
                name: &name_of(dot, is_current),
                action: PillAction::Desktops(DesktopAction::GoTo(dot.id)),
            };
            ui.record_choice(control, is_current);
            let place = Rect::new(slot.x + (SLOT - DOT) / 2.0, DOT_TOP, DOT, DOT);
            ui.canvas.fill(place, DOT / 2.0, dot_color);
        }
        if let Some(Stretch { left, width }) = moment.capsule {
            let place = Rect::new(left, DOT_TOP, width, DOT);
            ui.canvas.fill(place, DOT / 2.0, ui.theme.accent);
        }
        self.draw_plus(ui, moment.feel.presence())
    }

    /// The control is always recorded: the keyboard and screen readers have no pointer to show it.
    fn draw_plus(&self, ui: &mut Ui<'_, '_, PillAction>, presence: f32) -> Result<()> {
        let count = self.dots.len();
        let Some(area) = slots().nth(count) else {
            return Ok(());
        };
        let has_focus = ui.focus() == Some(count);
        ui.region(Slot {
            area,
            name: "New desktop",
            action: PillAction::Desktops(DesktopAction::Add),
        });
        let strength = if has_focus { 1.0 } else { presence };
        if strength <= 0.0 {
            return Ok(());
        }
        let color = ui.theme.text.with_alpha(strength);
        let style = TextStyle {
            size: PLUS_SIZE,
            ..TextRole::Icon.style(color, Align::Center)
        };
        ui.canvas.text(PLUS.encode_utf8(&mut [0; 4]), area, &style)
    }
}

/// The places of the controls, from left to right, side by side.
fn slots() -> impl Iterator<Item = Rect> {
    let height = BAR_HEIGHT - 2.0 * SLOT_INSET;
    std::iter::successors(Some(PADDING), |left| Some(left + SLOT))
        .map(move |left| Rect::new(left, SLOT_INSET, SLOT, height))
}

/// What screen readers announce.
fn name_of(dot: &DesktopDot, is_current: bool) -> String {
    if is_current {
        format!("{}, current", dot.name)
    } else {
        dot.name.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Point;

    fn pill(count: u8, current: Option<usize>) -> DesktopsPill {
        let dots = (1..=count).map(|number| DesktopDot {
            id: DesktopId::from_bytes([number; 16]),
            name: format!("Desktop {number}"),
        });
        DesktopsPill {
            dots: dots.collect(),
            current,
        }
    }

    #[test]
    fn the_controls_fill_the_pill_without_a_gap() {
        assert_eq!(pill(3, None).width(), 112.0);
        let control_at = |x| {
            let at = Point { x, y: 24.0 };
            slots().take(4).position(|slot| at.is_in(slot))
        };
        assert_eq!(control_at(3.9), None);
        assert_eq!(control_at(4.0), Some(0));
        assert_eq!(control_at(29.9), Some(0));
        assert_eq!(control_at(30.0), Some(1));
        assert_eq!(control_at(81.9), Some(2));
        // The control that adds a desktop.
        assert_eq!(control_at(82.0), Some(3));
        assert_eq!(control_at(108.0), None);
    }

    #[test]
    fn the_capsule_rests_in_the_middle_of_its_slot() {
        assert_eq!(pill(3, Some(0)).mark(), Some(6.0));
        assert_eq!(pill(3, Some(2)).mark(), Some(58.0));
        assert_eq!(pill(3, None).mark(), None);
    }

    #[test]
    fn the_current_desktop_says_so() {
        let pill = pill(2, Some(1));
        assert_eq!(name_of(&pill.dots[0], false), "Desktop 1");
        assert_eq!(name_of(&pill.dots[1], true), "Desktop 2, current");
    }
}
