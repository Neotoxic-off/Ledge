//! What the bar does to leave the screen, and to come back.

use std::time::Instant;

use ledge_core::switch::Switch;
use ledge_win::{
    Result,
    appbar::{Edge, Reservation},
    monitors::Monitor,
    surface::{Bounds, Pose, pointer_position},
};

use super::{
    Bar, PillKind, Scene,
    layout::{BAR_HEIGHT, EDGE_GAP, to_pixels},
};
use crate::panel::to_single;

/// Thick enough for the pointer, too thin to take a click meant for a window.
const BRINK: u32 = 2;
/// The bar with the free space around it.
const BAND: f32 = BAR_HEIGHT + 2.0 * EDGE_GAP;

impl Bar {
    /// Leaves after a pause without use, or stays with a strip of the screen kept for it.
    pub(super) fn follow_use(&mut self, scene: &Scene<'_>, now: Instant) -> Result<()> {
        self.keep_space(scene.hides)?;
        let is_used = self.has_panel
            || self.drag.is_some()
            || self.keyboard.is_some()
            || self.files.due().is_some()
            || self.hover.shown().is_some()
            || (!self.retreat.is_leaving() && self.is_under_pointer()?);
        let was_gone = self.retreat.is_gone(now);
        let timing = (scene.motion, now);
        if let Some(due) = self.retreat.update(scene.hides, is_used, timing) {
            scene.features.alarm.ring_at(due);
        }
        if was_gone && !self.retreat.is_gone(now) {
            self.show_pills(now);
        }
        Ok(())
    }

    /// The pointer touched the edge of the screen.
    pub(super) fn call_back(&mut self) {
        let now = Instant::now();
        self.retreat.call_back(now);
        self.show_pills(now);
    }

    /// Moves the pills while the bar leaves or comes back. Returns true while it does.
    pub(super) fn slide(&mut self, now: Instant) -> Result<bool> {
        let Some(progress) = self.retreat.moved_to(now) else {
            return Ok(false);
        };
        let outwards = match self.edge {
            Edge::Bottom => BAND,
            Edge::Top => -BAND,
        };
        let pose = Pose {
            scale: 1.0,
            anchor: (0.0, 0.0),
            opacity: 1.0,
            shift: outwards * to_single(progress),
        };
        self.dock.surface().set_pose(pose)?;
        for pill in &self.pills {
            pill.surface().set_pose(Pose {
                opacity: pill.opacity(),
                ..pose
            })?;
        }
        if self.retreat.is_gone(now) {
            self.show_pills(now);
        }
        Ok(true)
    }

    /// Shows the pills, or the thin window that waits for the pointer when they are gone.
    pub(super) fn show_pills(&mut self, now: Instant) {
        let is_gone = self.retreat.is_gone(now);
        // First, so that it stays under them.
        self.dock.surface().set_visible(!self.is_aside && !is_gone);
        for pill in self.pills.iter().filter(|pill| pill.has_content()) {
            let is_there = pill.opacity() > 0.0;
            pill.surface()
                .set_visible(!self.is_aside && !is_gone && is_there);
        }
        self.brink.set_visible(!self.is_aside && is_gone);
        if is_gone {
            self.hint.dismiss();
        }
    }

    fn is_under_pointer(&self) -> Result<bool> {
        let (x, y) = pointer_position()?;
        let band = strip(&self.monitor, self.edge, to_pixels(BAND, self.scale()));
        let mut places = self
            .pills
            .iter()
            .filter(|pill| pill.has_content())
            .map(|pill| pill.surface().bounds());
        let is_beside =
            |pill: Bounds| (pill.x..pill.x.saturating_add_unsigned(pill.width)).contains(&x);
        let is_level = (band.y..band.y.saturating_add_unsigned(band.height)).contains(&y);
        Ok(is_level && places.any(is_beside))
    }

    /// A bar that hides leaves the whole screen to the windows.
    fn keep_space(&mut self, hides: Switch) -> Result<()> {
        if hides.is_on() {
            self.reservation = None;
            return Ok(());
        }
        if self.reservation.is_none() {
            let apps = self.pills.iter().find(|pill| pill.kind == PillKind::Apps);
            self.reservation = apps
                .map(|pill| Reservation::new(pill.surface()))
                .transpose()?;
            self.reserve_space();
        }
        Ok(())
    }
}

pub(super) fn brink_of(monitor: &Monitor, edge: Edge) -> Bounds {
    strip(monitor, edge, BRINK)
}

fn strip(monitor: &Monitor, edge: Edge, height: u32) -> Bounds {
    let screen = monitor.bounds;
    let y = match edge {
        Edge::Top => screen.y,
        Edge::Bottom => screen
            .y
            .saturating_add_unsigned(screen.height.saturating_sub(height)),
    };
    Bounds {
        y,
        height,
        ..screen
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::monitors::MonitorRole;

    use super::*;

    #[test]
    fn the_strip_lies_along_its_edge() {
        let monitor = Monitor {
            name: String::new(),
            role: MonitorRole::Primary,
            bounds: Bounds {
                x: 0,
                y: -418,
                width: 1920,
                height: 1080,
            },
            scale: 1.0,
        };
        let place = |edge| {
            let area = brink_of(&monitor, edge);
            (area.x, area.y, area.width, area.height)
        };
        assert_eq!(place(Edge::Top), (0, -418, 1920, 2));
        assert_eq!(place(Edge::Bottom), (0, 660, 1920, 2));
    }
}
