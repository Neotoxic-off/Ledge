//! Opens the bar on the primary screen, as large as the texts of Windows ask.

use anyhow::Context;
use ledge_win::{
    ease_of_access::{self, TextScale},
    monitors::{self, Monitor, MonitorRole},
};

use super::{App, edge_of};
use crate::{bar::Bar, ui::to_dip};

/// A bar this much larger already takes a lot of the height of a laptop.
const MOST: f32 = 1.5;
/// The pills with their usual content need this width.
const NEEDED: f32 = 1200.0;

impl App {
    pub(super) fn open_bar(&mut self) -> anyhow::Result<()> {
        // The old bar gives its space back before the new one asks for it.
        self.bar = None;
        self.bar_text = ease_of_access::read()?.text_scale;
        let monitors = monitors::list().context("cannot list the screens")?;
        self.screen = monitors
            .into_iter()
            .find(|monitor| monitor.role == MonitorRole::Primary);
        let edge = edge_of(self.preferences.get().edge);
        self.bar = self
            .screen
            .as_ref()
            .map(|monitor| {
                let monitor = enlarged(monitor, self.bar_text);
                Bar::open(&self.compositor, monitor, edge, self.waker)
            })
            .transpose()?;
        Ok(())
    }

    /// Whether the main screen is not as the bar knows it.
    pub(super) fn has_moved_screen(&self) -> anyhow::Result<bool> {
        let monitors = monitors::list().context("cannot list the screens")?;
        let main = monitors
            .iter()
            .find(|monitor| monitor.role == MonitorRole::Primary);
        Ok(main != self.screen.as_ref())
    }

    /// Builds the bar again when the user changed the size of the texts.
    pub(super) fn follow_text_size(&mut self, text_scale: TextScale) -> anyhow::Result<()> {
        if self.bar.is_none() || self.bar_text == text_scale {
            return Ok(());
        }
        // The pills that the panels are joined to move.
        self.panels.clear();
        self.open_bar()
    }
}

fn enlarged(monitor: &Monitor, wanted: TextScale) -> Monitor {
    let width = to_dip(monitor.bounds.width.cast_signed(), monitor.scale);
    Monitor {
        scale: monitor.scale * wanted.at_most(MOST.min(width / NEEDED)),
        ..monitor.clone()
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::surface::Bounds;

    use super::*;

    fn scale_on(width: u32) -> TextScale {
        let monitor = Monitor {
            name: String::new(),
            role: MonitorRole::Primary,
            bounds: Bounds {
                x: 0,
                y: 0,
                width,
                height: 1080,
            },
            scale: 1.0,
        };
        TextScale(enlarged(&monitor, TextScale(2.0)).scale)
    }

    #[test]
    fn the_bar_grows_only_where_its_pills_fit() {
        assert_eq!(scale_on(2560), TextScale(MOST));
        assert_eq!(scale_on(1500), TextScale(1.25));
        assert_eq!(scale_on(1080), TextScale::USUAL);
    }
}
