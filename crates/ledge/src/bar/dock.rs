//! The sheet of glass that carries every pill, with its shadow. Clicks go through it.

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
/// Between the first or the last pill and the end of the sheet.
const PADDING: f32 = 4.0;
/// The line between two pills.
const LINE: (f32, f32) = (1.0, 22.0);
const LINE_ALPHA: f32 = 0.14;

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
        let mut sides: Vec<(f32, f32)> = pills
            .map(|pill| {
                let left = pill.x - screen;
                let right = left.saturating_add_unsigned(pill.width);
                (to_dip(left, scale), to_dip(right, scale))
            })
            .collect();
        sides.sort_by(|one, other| one.0.total_cmp(&other.0));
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
        let sheet = sheet_under(sides, top);
        self.surface.draw(|canvas| {
            if sheet.width <= 0.0 {
                return Ok(());
            }
            theme.draw_ground(canvas, sheet, RADIUS)?;
            for middle in borders(sides) {
                let line = Rect::new(
                    middle - LINE.0 / 2.0,
                    top + (BAR_HEIGHT - LINE.1) / 2.0,
                    LINE.0,
                    LINE.1,
                );
                canvas.fill(line, 0.0, theme.text.with_alpha(LINE_ALPHA));
            }
            Ok(())
        })?;
        self.surface.set_glass(theme.glass(sheet), RADIUS)
    }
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

fn sheet_under(sides: &[(f32, f32)], top: f32) -> Rect {
    let Some(&(left, _)) = sides.first() else {
        return Rect::new(0.0, top, 0.0, BAR_HEIGHT);
    };
    let right = sides.iter().map(|side| side.1).fold(left, f32::max);
    Rect::new(
        left - PADDING,
        top,
        right - left + 2.0 * PADDING,
        BAR_HEIGHT,
    )
}

/// Half way between each pill and the next.
fn borders(sides: &[(f32, f32)]) -> impl Iterator<Item = f32> {
    let next = sides.iter().skip(1);
    sides
        .iter()
        .zip(next)
        .map(|(one, other)| f32::midpoint(one.1, other.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_goes_from_the_first_pill_to_the_last() {
        let sides = [(100.0, 150.0), (154.0, 300.0)];
        let sheet = sheet_under(&sides, 40.0);
        assert_eq!((sheet.x, sheet.right()), (96.0, 304.0));
        assert_eq!(borders(&sides).collect::<Vec<_>>(), [152.0]);
        assert!(sheet_under(&[], 40.0).width <= 0.0);
    }
}
