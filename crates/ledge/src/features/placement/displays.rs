//! The screens, in the units of the pure logic.

use ledge_core::{
    geometry::Rect,
    identity::MonitorId,
    spaces::{Placement, Screen},
};
use ledge_win::{
    monitors::{self, MonitorRole, Workspace},
    surface::Bounds,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    pub screen: Screen,
    pub role: MonitorRole,
    /// Real pixels per device-independent pixel.
    pub scale: f32,
}

impl From<Workspace> for Display {
    fn from(space: Workspace) -> Self {
        Self {
            screen: Screen {
                monitor: MonitorId(space.monitor.name),
                work_area: to_rect(space.area),
            },
            role: space.monitor.role,
            scale: space.monitor.scale,
        }
    }
}

/// The connected screens, the primary one first.
pub fn displays() -> Vec<Display> {
    let spaces = monitors::workspaces().unwrap_or_else(|error| {
        eprintln!("ledge: cannot list the screens: {error}");
        Vec::new()
    });
    spaces.into_iter().map(Display::from).collect()
}

/// The screen with this name, or the primary one.
pub fn display_of<'a>(displays: &'a [Display], monitor: &MonitorId) -> Option<&'a Display> {
    displays
        .iter()
        .find(|display| display.screen.monitor == *monitor)
        .or_else(|| displays.first())
}

/// Where a saved window goes on the screens connected now.
pub fn rect_of(placement: &Placement, displays: &[Display]) -> Option<Rect> {
    let display = display_of(displays, &placement.monitor)?;
    Some(placement.rect(display.screen.work_area))
}

pub fn to_rect(bounds: Bounds) -> Rect {
    let length = |pixels| i32::try_from(pixels).unwrap_or(i32::MAX);
    Rect::new(
        bounds.x,
        bounds.y,
        length(bounds.width),
        length(bounds.height),
    )
}

pub fn to_bounds(rect: Rect) -> Bounds {
    let length = |pixels| u32::try_from(pixels).unwrap_or(0);
    Bounds {
        x: rect.x,
        y: rect.y,
        width: length(rect.width),
        height: length(rect.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(name: &str) -> Display {
        Display {
            screen: Screen {
                monitor: MonitorId(name.to_owned()),
                work_area: Rect::new(0, 0, 100, 100),
            },
            role: MonitorRole::Secondary,
            scale: 1.0,
        }
    }

    #[test]
    fn a_missing_screen_gives_the_first_one() {
        let displays = [display("a"), display("b")];
        let found = |name: &str| display_of(&displays, &MonitorId(name.to_owned()));
        assert_eq!(found("b"), Some(&displays[1]));
        assert_eq!(found("gone"), Some(&displays[0]));
        assert_eq!(display_of(&[], &MonitorId("a".to_owned())), None);
    }

    #[test]
    fn rectangles_survive_the_round_trip() {
        let rect = Rect::new(-1080, -418, 1080, 1920);
        assert_eq!(to_rect(to_bounds(rect)), rect);
        assert_eq!(to_bounds(Rect::new(0, 0, -5, 3)).width, 0);
    }
}
