//! Window positions that survive a change of screen or resolution.

use serde::{Deserialize, Serialize};

use crate::geometry::{Rect, to_pixels};
use crate::identity::MonitorId;

/// Positions are stored in ten-thousandths of the work area.
const SCALE: i32 = 10_000;
/// Part of a window that must stay on the screen, in pixels, so that it can be grabbed.
const VISIBLE: i32 = 80;

choices! {
    #[derive(Default)]
    WindowState {
        #[default]
        Normal => "Normal",
        Maximized => "Maximized",
        Minimized => "Minimized",
    }
}

/// A window position relative to the work area of a monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub monitor: MonitorId,
    pub state: WindowState,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Placement {
    #[must_use]
    pub fn new(monitor: MonitorId, state: WindowState, window: Rect, work_area: Rect) -> Self {
        let relative = |pixels, size| rescale(pixels, SCALE, size);
        Self {
            monitor,
            state,
            x: relative(window.x.saturating_sub(work_area.x), work_area.width),
            y: relative(window.y.saturating_sub(work_area.y), work_area.height),
            width: relative(window.width, work_area.width),
            height: relative(window.height, work_area.height),
        }
    }

    /// The rectangle in a work area, with the title bar always reachable.
    #[must_use]
    pub fn rect(&self, work_area: Rect) -> Rect {
        let pixels = |relative, size| rescale(relative, size, SCALE);
        let width = pixels(self.width, work_area.width).max(1);
        let height = pixels(self.height, work_area.height).max(1);
        let visible = VISIBLE.min(width);
        let leftmost = work_area.x.saturating_sub(width).saturating_add(visible);
        let rightmost = work_area.right().saturating_sub(visible);
        let lowest = work_area.bottom().saturating_sub(VISIBLE);
        let x = work_area.x.saturating_add(pixels(self.x, work_area.width));
        let y = work_area.y.saturating_add(pixels(self.y, work_area.height));
        Rect {
            x: x.min(rightmost).max(leftmost),
            y: y.min(lowest).max(work_area.y),
            width,
            height,
        }
    }
}

/// `value * to / from`, rounded to the nearest.
fn rescale(value: i32, to: i32, from: i32) -> i32 {
    let divisor = i128::from(from.max(1));
    let doubled = 2 * i128::from(value) * i128::from(to);
    let rounded = (doubled + divisor).div_euclid(2 * divisor);
    to_pixels(i64::try_from(rounded).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX }))
}
