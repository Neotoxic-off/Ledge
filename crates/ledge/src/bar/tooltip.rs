//! The name of what the pointer rests on, on a small sheet beside the bar.

use std::time::Instant;

use ledge_core::{
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};
use ledge_win::{
    Result,
    appbar::Edge,
    canvas::{Align, Color, Rect},
    monitors::Monitor,
    surface::{Bounds, Compositor, Pose, Surface},
};

use super::layout::beside;
use crate::{
    panel::to_single,
    ui::{TextRole, Theme},
};

const HEIGHT: f32 = 30.0;
const PADDING: f32 = 12.0;
const LONGEST: f32 = 360.0;
const TRAVEL: Dip = Dip(24.0);
const SMALLEST: f32 = 0.85;

/// A control of the bar, as the user should know it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hint {
    pub name: String,
    /// The place of the control, over the whole height of the bar.
    pub control: Bounds,
}

pub struct Tooltip {
    surface: Surface,
    shown: Option<(Hint, Theme)>,
    progress: Spring,
    size: (f32, f32),
    edge: Edge,
}

impl Tooltip {
    pub fn open(compositor: &Compositor, monitor: &Monitor) -> Result<Self> {
        let hidden = Bounds {
            width: 1,
            height: 1,
            ..monitor.bounds
        };
        Ok(Self {
            surface: compositor.surface("Ledge name", hidden, monitor.scale)?,
            shown: None,
            progress: Spring::new(0.0, Motion::Off, Instant::now()),
            size: (0.0, HEIGHT),
            edge: Edge::Bottom,
        })
    }

    /// Shows this name, or nothing.
    pub fn refresh(
        &mut self,
        wanted: Option<Hint>,
        (monitor, edge): (&Monitor, Edge),
        (theme, motion): (Theme, Motion),
    ) -> Result<()> {
        let Some(hint) = wanted else {
            if self.shown.take().is_some() {
                self.surface.set_visible(false);
            }
            return Ok(());
        };
        let latest = Some((hint, theme));
        if self.shown == latest {
            return Ok(());
        }
        let is_first = self.shown.is_none();
        self.shown = latest;
        self.edge = edge;
        self.draw(monitor)?;
        if is_first {
            let now = Instant::now();
            self.progress = Spring::new(0.0, motion, now).with_travel(TRAVEL);
            self.progress.retarget_for(Purpose::Open, 1.0, now);
            self.animate(now)?;
            self.surface.set_visible(true);
        }
        Ok(())
    }

    /// Returns true while the name grows.
    pub fn animate(&self, now: Instant) -> Result<bool> {
        if self.shown.is_none() {
            return Ok(false);
        }
        let progress = to_single(self.progress.sample(now).position);
        let side = match self.edge {
            Edge::Bottom => HEIGHT,
            Edge::Top => 0.0,
        };
        self.surface.set_pose(Pose {
            scale: SMALLEST + (1.0 - SMALLEST) * progress,
            anchor: (self.size.0 / 2.0, side),
            opacity: progress.clamp(0.0, 1.0),
        })?;
        Ok(!self.progress.is_settled(now))
    }

    fn draw(&mut self, monitor: &Monitor) -> Result<()> {
        let Some((hint, theme)) = &self.shown else {
            return Ok(());
        };
        let measured = TextRole::Label.style(Color::WHITE, Align::Center);
        let width = self.surface.measure(&hint.name, &measured, LONGEST)?.width;
        self.size = (width + 2.0 * PADDING, HEIGHT);
        let place = beside(hint.control, self.size, self.edge, monitor);
        self.surface.place(place, monitor.scale)?;
        let area = Rect::new(0.0, 0.0, self.size.0, HEIGHT);
        let radius = HEIGHT / 2.0;
        self.surface.draw(|canvas| {
            canvas.fill(area, radius, theme.background);
            canvas.stroke(area.inset(0.5), radius, 1.0, theme.border);
            let style = TextRole::Label.style(theme.text, Align::Center);
            canvas.text(&hint.name, area.inset(PADDING / 2.0), &style)
        })?;
        self.surface.set_glass(theme.glass(area), radius)
    }
}
