//! Shows where a dragged window would go, or where the next one opens.

use ledge_win::{
    Result,
    canvas::Rect,
    surface::{Bounds, Compositor, Surface},
};

use super::Zone;
use crate::{
    features::placement::to_bounds,
    ui::{Theme, to_dip},
};

const OUTLINE: f32 = 2.0;
const FILL_ALPHA: f32 = 0.12;

/// The marked place, which lets the clicks through.
#[derive(Default)]
pub struct DropZone {
    shown: Option<Surface>,
}

impl DropZone {
    /// Removes the mark.
    pub fn clear(&mut self) {
        self.shown = None;
    }

    /// Marks `zone`. The window that marks it exists only while there is one.
    pub fn follow(&mut self, compositor: &Compositor, zone: Zone, theme: Theme) -> Result<()> {
        let bounds = to_bounds(zone.area);
        match &mut self.shown {
            Some(surface) if surface.bounds() == bounds => Ok(()),
            Some(surface) => {
                surface.place(bounds, zone.scale)?;
                draw(surface, theme)
            }
            None => {
                let mut surface = compositor.untouchable_surface(bounds, zone.scale)?;
                draw(&mut surface, theme)?;
                surface.set_visible(true);
                self.shown = Some(surface);
                Ok(())
            }
        }
    }
}

fn draw(surface: &mut Surface, theme: Theme) -> Result<()> {
    let area = area_of(surface.bounds(), surface.scale());
    surface.draw(|canvas| {
        let fill = theme.accent.with_alpha(FILL_ALPHA);
        canvas.fill(area, theme.control_radius, fill);
        canvas.stroke(area, theme.control_radius, OUTLINE, theme.accent);
        Ok(())
    })
}

fn area_of(bounds: Bounds, scale: f32) -> Rect {
    let length = |pixels: u32| to_dip(i32::try_from(pixels).unwrap_or(i32::MAX), scale);
    Rect::new(0.0, 0.0, length(bounds.width), length(bounds.height))
}
