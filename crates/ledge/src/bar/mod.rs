//! The bar of one screen: a row of floating pills, each in its own window, so that clicks
//! between two pills reach the desktop.

mod layout;
mod pill;

use jiff::civil::DateTime;
use ledge_win::{
    Result,
    appbar::{Edge, Reservation},
    monitors::{Monitor, MonitorRole},
    surface::{Compositor, Input, SurfaceId},
};

use crate::ui::Theme;
use layout::{BAR_HEIGHT, EDGE_GAP, row};
use pill::{Pill, PillKind};

pub struct Bar {
    monitor: Monitor,
    edge: Edge,
    pills: Vec<Pill>,
    reservation: Option<Reservation>,
}

impl Bar {
    pub fn open(compositor: &Compositor, monitor: Monitor, edge: Edge) -> Result<Self> {
        let pills = kinds_for(monitor.role)
            .iter()
            .map(|&kind| Pill::open(compositor, kind, &monitor))
            .collect::<Result<Vec<_>>>()?;
        let reservation = pills
            .first()
            .map(|pill| Reservation::new(pill.surface()))
            .transpose()?;
        let bar = Self {
            monitor,
            edge,
            pills,
            reservation,
        };
        bar.reserve_space();
        Ok(bar)
    }

    /// Lays the pills out again and redraws those whose content changed.
    pub fn refresh(&mut self, now: DateTime, theme: Theme) -> Result<()> {
        let widths = self
            .pills
            .iter_mut()
            .map(|pill| pill.update(now, theme))
            .collect::<Result<Vec<f32>>>()?;
        let places = row(&widths, &self.monitor, self.edge);
        for (pill, place) in self.pills.iter_mut().zip(places) {
            pill.show_at(place, self.monitor.scale)?;
        }
        Ok(())
    }

    /// Returns false when the surface does not belong to this bar.
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> bool {
        let Some(pill) = self.pills.iter_mut().find(|pill| pill.id() == surface) else {
            return false;
        };
        pill.handle(input);
        if input == Input::ReservationMoved {
            self.reserve_space();
        }
        true
    }

    fn reserve_space(&self) {
        if let Some(reservation) = &self.reservation {
            let thickness = layout::to_pixels(BAR_HEIGHT + 2.0 * EDGE_GAP, self.monitor.scale);
            reservation.reserve(self.monitor.bounds, self.edge, thickness);
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        // The reservation belongs to a pill's window, so it ends before the pills close.
        self.reservation = None;
    }
}

const fn kinds_for(role: MonitorRole) -> &'static [PillKind] {
    match role {
        MonitorRole::Primary => &[PillKind::Start, PillKind::Clock],
        MonitorRole::Secondary => &[PillKind::Clock],
    }
}
