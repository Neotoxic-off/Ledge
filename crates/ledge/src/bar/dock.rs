//! The islands of glass under the pills, with their shadows. Clicks go through them.

use ledge_win::{
    Result,
    appbar::Edge,
    canvas::Rect,
    monitors::Monitor,
    surface::{Bounds, Compositor, Surface},
};

use super::layout::{BAR_HEIGHT, EDGE_GAP, RADIUS, to_pixels};
use crate::ui::{Theme, to_dip};

/// Room for the shadow, on the side of the screen.
const SHADOW: f32 = 40.0;

/// Closer than this, two pills touch.
const TOUCH: f32 = 0.1;

pub struct Dock {
    surface: Surface,
    edge: Edge,
    /// What is drawn: the left and the right of each pill, from left to right, and the colours.
    drawn: Option<(Vec<(f32, f32)>, Theme)>,
}

impl Dock {
    pub fn open(compositor: &Compositor, monitor: &Monitor, edge: Edge) -> Result<Self> {
        let surface = compositor.untouchable_surface(place_of(monitor, edge), monitor.scale)?;
        surface.set_visible(true);
        Ok(Self {
            surface,
            edge,
            drawn: None,
        })
    }

    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    pub fn follow_edge(&mut self, monitor: &Monitor, edge: Edge) -> Result<()> {
        self.edge = edge;
        self.drawn = None;
        self.surface.place(place_of(monitor, edge), monitor.scale)
    }

    /// Goes under pills at these places, wherever they are on their way.
    pub fn carry(&mut self, pills: impl Iterator<Item = Bounds>, theme: Theme) -> Result<()> {
        let (screen, scale) = (self.surface.bounds().x, self.surface.scale());
        let sides = pills
            .map(|pill| {
                let left = pill.x - screen;
                let right = left.saturating_add_unsigned(pill.width);
                (to_dip(left, scale), to_dip(right, scale))
            })
            .fold(Vec::new(), join);
        let wanted = Some((sides, theme));
        if self.drawn != wanted {
            self.drawn = wanted;
            self.draw()?;
        }
        Ok(())
    }

    fn draw(&mut self) -> Result<()> {
        let Some((sides, theme)) = &self.drawn else {
            return Ok(());
        };
        let top = match self.edge {
            Edge::Top => EDGE_GAP,
            Edge::Bottom => SHADOW,
        };
        let islands: Vec<Rect> = sides
            .iter()
            .map(|&(left, right)| Rect::new(left, top, right - left, BAR_HEIGHT))
            .collect();
        self.surface.draw(|canvas| {
            islands
                .iter()
                .try_for_each(|&island| theme.draw_ground(canvas, island, RADIUS))
        })?;
        let glasses: Vec<Rect> = islands.iter().map(|&island| theme.glass(island)).collect();
        self.surface.set_glasses(&glasses, RADIUS)
    }
}

/// Pills that touch share an island.
fn join(mut islands: Vec<(f32, f32)>, (left, right): (f32, f32)) -> Vec<(f32, f32)> {
    match islands.last_mut() {
        Some(last) if (left - last.1).abs() < TOUCH => last.1 = right,
        _ => islands.push((left, right)),
    }
    islands
}

/// The strip along the edge of the screen that holds the sheet and its shadow.
fn place_of(monitor: &Monitor, edge: Edge) -> Bounds {
    let screen = monitor.bounds;
    let height = to_pixels(BAR_HEIGHT + EDGE_GAP + SHADOW, monitor.scale);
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
    use super::*;

    #[test]
    fn only_pills_that_touch_share_an_island() {
        let pills = [(0.0, 50.0), (50.0, 80.0), (88.0, 120.0)];
        let islands = pills.into_iter().fold(Vec::new(), join);
        assert_eq!(islands, [(0.0, 80.0), (88.0, 120.0)]);
    }
}
