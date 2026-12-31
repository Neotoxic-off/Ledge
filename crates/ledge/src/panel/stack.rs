//! The panels on screen: one open, and those that are still closing.

use std::{rc::Rc, time::Instant};

use ledge_core::settings::Look;
use ledge_win::{
    Result,
    appbar::Edge,
    ease_of_access::EaseOfAccess,
    monitors::Monitor,
    surface::{Bounds, Compositor, Input, SurfaceId},
    windows_list::{self, WindowId},
};

use super::{Appearance, Backdrop, Host, Panel};
use crate::{bar::PillKind, features::PanelKind};

#[derive(Default)]
pub struct PanelStack {
    panels: Vec<Attached>,
    backdrop: Option<Rc<Backdrop>>,
    /// The window that had the keyboard before the panels.
    previous: Option<WindowId>,
}

/// A panel with the pill it is joined to.
struct Attached {
    panel: Panel,
    kind: PanelKind,
    pill: Option<PillKind>,
}

/// Where a panel grows from.
pub struct Origin<'a> {
    pub monitor: &'a Monitor,
    pub edge: Edge,
    /// The pill that opens up; `None` when the panel grows from one of its icons.
    pub pill: Option<PillKind>,
    pub bounds: Bounds,
    /// The whole pill, when it turns into the panel.
    pub grown: Option<Bounds>,
    /// The window of the bar: a panel next to it comes out from behind it.
    pub bar: WindowId,
}

impl PanelStack {
    /// Closes or reopens the panel of this kind when it is on screen. Returns false otherwise.
    pub fn toggle(&mut self, kind: PanelKind) -> bool {
        let Some(shown) = self.latest(kind) else {
            return false;
        };
        shown.panel.toggle();
        if shown.panel.is_opening() {
            self.close_all_but(kind);
        } else {
            self.give_focus_back();
        }
        true
    }

    /// Opens a panel; the others close at the same time.
    pub fn open(
        &mut self,
        compositor: &Compositor,
        origin: &Origin<'_>,
        (kind, view): (PanelKind, Box<dyn Host>),
        appearance: Appearance,
    ) -> Result<()> {
        self.remember_focus();
        self.close_all_but(kind);
        let panel = Panel::open(compositor, origin, view, appearance, self.backdrop.clone())?;
        self.panels.push(Attached {
            panel,
            kind,
            pill: origin.pill,
        });
        Ok(())
    }

    /// Gives the keyboard to the panel of this kind. Windows may refuse; the mouse still works.
    pub fn focus(&self, kind: PanelKind) -> bool {
        self.panels
            .iter()
            .any(|shown| shown.kind == kind && shown.panel.take_focus())
    }

    pub fn is_open(&self, kind: PanelKind) -> bool {
        self.panels
            .iter()
            .any(|shown| shown.kind == kind && shown.panel.is_opening())
    }

    pub fn restyle(&mut self, look: &Look, ease: EaseOfAccess) {
        for shown in &mut self.panels {
            shown.panel.restyle(Appearance::new(look, shown.kind, ease));
        }
    }

    /// Puts a picture behind every panel, or takes it away.
    pub fn set_backdrop(&mut self, backdrop: Option<Rc<Backdrop>>) {
        for shown in &mut self.panels {
            shown.panel.set_backdrop(backdrop.as_ref());
        }
        self.backdrop = backdrop;
    }

    pub fn clear(&mut self) {
        self.panels.clear();
        self.previous = None;
    }

    pub fn is_attached_to(&self, pill: PillKind) -> bool {
        self.panels.iter().any(|shown| shown.pill == Some(pill))
    }

    /// How far this pill has turned into its panel, or `None` when it is only a pill.
    pub fn growth_of(&self, pill: PillKind) -> Option<f32> {
        let mut own = self.panels.iter().filter(|shown| shown.pill == Some(pill));
        own.find_map(|shown| shown.panel.growth())
    }

    pub fn has_open(&self) -> bool {
        self.panels.iter().any(|shown| shown.panel.is_opening())
    }

    pub fn close_all(&mut self) {
        for shown in &mut self.panels {
            shown.panel.close();
        }
    }

    /// The same kind can be there twice, while an older one closes.
    fn latest(&mut self, kind: PanelKind) -> Option<&mut Attached> {
        self.panels
            .iter_mut()
            .rev()
            .find(|shown| shown.kind == kind)
    }

    /// Returns false when the surface is not one of a panel.
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> bool {
        let owner = self
            .panels
            .iter_mut()
            .find(|shown| shown.panel.owns(surface));
        let Some(shown) = owner else {
            return false;
        };
        let was_open = shown.panel.is_opening();
        shown.panel.handle(input);
        if was_open && !shown.panel.is_opening() {
            self.give_focus_back();
        }
        true
    }

    /// Lets the views take what the workers reported.
    pub fn refresh(&mut self) {
        for shown in &mut self.panels {
            shown.panel.refresh();
        }
    }

    /// Draws every panel as it is now and drops those that have closed. Returns how many were
    /// dropped.
    pub fn animate(&mut self) -> Result<usize> {
        let before = self.panels.len();
        self.panels.retain(|shown| !shown.panel.is_gone());
        let now = Instant::now();
        for shown in &mut self.panels {
            shown.panel.animate(now)?;
        }
        Ok(before - self.panels.len())
    }

    /// True while a frame is still needed: a panel moves, or has just closed.
    pub fn is_moving(&self) -> bool {
        self.panels
            .iter()
            .any(|shown| shown.panel.is_moving() || shown.panel.is_gone())
    }

    fn has_focus(&self) -> bool {
        windows_list::foreground().is_some_and(|front| {
            self.panels
                .iter()
                .any(|shown| shown.panel.window_id() == front)
        })
    }

    fn remember_focus(&mut self) {
        if !self.has_focus() {
            self.previous = windows_list::foreground();
        }
    }

    /// Does nothing when the user, or what they chose in the panel, went to another window.
    fn give_focus_back(&mut self) {
        if let Some(window) = self.previous.filter(|_| self.has_focus()) {
            // The window may have closed meanwhile.
            let _is_back = windows_list::focus(window);
        }
    }

    fn close_all_but(&mut self, kind: PanelKind) {
        for shown in self.panels.iter_mut().filter(|shown| shown.kind != kind) {
            shown.panel.close();
        }
    }
}
