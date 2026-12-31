//! Darkens the screens around the active window.

use ledge_core::window_rules::Dimming;
use ledge_win::{
    Result,
    canvas::{Color, Rect},
    surface::{Compositor, Surface},
    windows_list::WindowId,
};

use crate::{
    features::placement::{displays, to_bounds},
    ui::to_dip,
};

/// One veil for each screen, just behind the active window. The bar stays clear.
#[derive(Default)]
pub struct Dims {
    wanted: Option<(Dimming, WindowId)>,
    is_stale: bool,
    drawn: Option<Dimming>,
    veils: Vec<Surface>,
}

impl Dims {
    /// `front` is the window that stays clear. Without one, nothing is dark.
    pub fn follow(&mut self, dimming: Dimming, front: Option<WindowId>) {
        self.wanted = front
            .filter(|_| dimming != Dimming::MIN)
            .map(|front| (dimming, front));
        self.is_stale = true;
    }

    /// Applies the last change, if any.
    pub fn show(&mut self, compositor: &Compositor) -> Result<()> {
        if !std::mem::take(&mut self.is_stale) {
            return Ok(());
        }
        let Some((dimming, front)) = self.wanted else {
            self.veils.clear();
            return Ok(());
        };
        let screens = displays();
        let areas = || screens.iter().map(|one| to_bounds(one.screen.work_area));
        if self.drawn != Some(dimming) || !areas().eq(self.veils.iter().map(Surface::bounds)) {
            let veils = areas()
                .zip(&screens)
                .map(|(area, display)| compositor.untouchable_surface(area, display.scale));
            self.veils = veils.collect::<Result<_>>()?;
            for veil in &mut self.veils {
                draw(veil, dimming)?;
            }
            self.drawn = Some(dimming);
        }
        for veil in &self.veils {
            veil.go_behind(front)?;
            veil.set_visible(true);
        }
        Ok(())
    }
}

fn draw(veil: &mut Surface, dimming: Dimming) -> Result<()> {
    let (bounds, scale) = (veil.bounds(), veil.scale());
    let length = |pixels: u32| to_dip(i32::try_from(pixels).unwrap_or(i32::MAX), scale);
    let area = Rect::new(0.0, 0.0, length(bounds.width), length(bounds.height));
    let dark = Color::BLACK.with_alpha(f32::from(dimming.get()) / 100.0);
    veil.draw(|canvas| {
        canvas.fill(area, 0.0, dark);
        Ok(())
    })
}
