//! A panel that comes out of a pill, and goes back into it.

mod backdrop;
mod geometry;
mod keys;
mod stack;
mod view;

use std::{rc::Rc, time::Instant};

use ledge_core::{
    settings::Look,
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};
use ledge_win::{
    Result,
    appbar::Edge,
    automation::Assist,
    ease_of_access::{EaseOfAccess, TextScale},
    monitors::Monitor,
    surface::{Bounds, Compositor, Input, Surface, SurfaceId},
    windows_list::WindowId,
};

use crate::{
    bar::to_pixels,
    features::PanelKind,
    ui::{Place, Point, Theme},
};
pub use backdrop::Backdrop;
use geometry::{MARGIN, Placement, enlarged};
pub use geometry::{PanelSize, to_single};
pub use keys::KeyHint;
pub use stack::{Origin, PanelStack};
use view::ViewInput;
pub use view::{Host, Hosted, Response, View};

const CLOSED: f64 = 0.0;
const OPEN: f64 = 1.0;
/// What the opening stands for on the screen, which gives it its bounce.
const TRAVEL: Dip = Dip(60.0);

/// The motion of the look, unless the user turned the animations of Windows off.
pub const fn allowed_motion(motion: Motion, ease: EaseOfAccess) -> Motion {
    if ease.has_animations {
        motion
    } else {
        Motion::Off
    }
}

/// How a panel looks and moves.
#[derive(Debug, Clone, Copy)]
pub struct Appearance {
    pub theme: Theme,
    pub motion: Motion,
    pub text_scale: TextScale,
}

impl Appearance {
    /// What the user asked of Windows wins over the look.
    pub fn new(look: &Look, kind: PanelKind, ease: EaseOfAccess) -> Self {
        Self {
            theme: Theme::new(look, Some(kind)).with_contrast(ease.contrast),
            motion: allowed_motion(look.motion, ease),
            text_scale: ease.text_scale,
        }
    }
}

/// What a panel comes out of.
struct Source {
    monitor: Monitor,
    edge: Edge,
    bounds: Bounds,
    grown: Option<Bounds>,
    bar: WindowId,
}

impl From<&Origin<'_>> for Source {
    fn from(origin: &Origin<'_>) -> Self {
        Self {
            monitor: origin.monitor.clone(),
            edge: origin.edge,
            bounds: origin.bounds,
            grown: origin.grown,
            bar: origin.bar,
        }
    }
}

impl Source {
    fn placement(&self, size: PanelSize, text_scale: TextScale) -> (Placement, f32) {
        let screen = enlarged((self.bounds, self.edge), &self.monitor, size, text_scale);
        let growing = self
            .grown
            .filter(|pill| pill.width <= to_pixels(size.width, screen.scale));
        let placement = match growing {
            Some(pill) => Placement::over(pill, self.edge, &screen, size),
            None => Placement::beside(self.bounds, self.edge, &screen, size),
        };
        (placement, screen.scale)
    }
}

pub struct Panel {
    body: Surface,
    placement: Placement,
    theme: Theme,
    text_scale: TextScale,
    progress: Spring,
    /// The progress that was last drawn.
    drawn: Option<f64>,
    origin: Source,
    view: Box<dyn Host>,
    backdrop: Option<Rc<Backdrop>>,
    is_stale: bool,
    /// The view moved at the last frame: its final state is still to be drawn.
    was_moving: bool,
}

impl Panel {
    /// Opens a panel that grows away from the bar.
    pub fn open(
        compositor: &Compositor,
        origin: &Origin<'_>,
        view: Box<dyn Host>,
        appearance: Appearance,
        backdrop: Option<Rc<Backdrop>>,
    ) -> Result<Self> {
        let origin = Source::from(origin);
        let (placement, scale) = origin.placement(view.size(), appearance.text_scale);
        let now = Instant::now();
        let mut progress = Spring::new(CLOSED, appearance.motion, now).with_travel(TRAVEL);
        progress.retarget_for(Purpose::Open, OPEN, now);
        let mut panel = Self {
            body: compositor.surface(view.name(), placement.body, scale)?,
            placement,
            theme: appearance.theme,
            text_scale: appearance.text_scale,
            progress,
            drawn: None,
            origin,
            view,
            backdrop,
            is_stale: true,
            was_moving: false,
        };
        panel.view.set_motion(appearance.motion);
        // Screen readers ignore what a hidden window says. Nothing shows before the next commit.
        panel.body.set_visible(true);
        panel.settle_order();
        panel.animate(now)?;
        Ok(panel)
    }

    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.body.id() == surface
    }

    pub fn window_id(&self) -> WindowId {
        self.body.window_id()
    }

    /// Takes the keyboard. Windows may refuse; the panel still works with the mouse.
    pub fn take_focus(&self) -> bool {
        let has_focus = self.body.focus();
        self.settle_order();
        has_focus
    }

    /// The margin of the panel must not take the clicks meant for the bar.
    fn settle_order(&self) {
        self.body.let_through(&self.placement.holes());
        if self.placement.covers_pill() {
            return;
        }
        if let Err(error) = self.body.go_behind(self.origin.bar) {
            // The bar may have been opened again meanwhile.
            eprintln!("ledge: a panel stays in front of the bar: {error}");
        }
    }

    /// Turns back from the current position, whatever the panel was doing.
    pub fn toggle(&mut self) {
        let (purpose, target) = if self.is_opening() {
            (Purpose::Close, CLOSED)
        } else {
            (Purpose::Open, OPEN)
        };
        self.progress.retarget_for(purpose, target, Instant::now());
    }

    pub fn close(&mut self) {
        if self.is_opening() {
            self.toggle();
        }
    }

    pub fn is_opening(&self) -> bool {
        self.progress.target() > CLOSED
    }

    /// How far the pill has turned into this panel, or `None` when the panel is next to it.
    pub fn growth(&self) -> Option<f32> {
        self.placement
            .covers_pill()
            .then(|| to_single(self.progress.sample(Instant::now()).position).max(0.0))
    }

    /// Closed, with nothing left to show: the panel can be dropped.
    pub fn is_gone(&self) -> bool {
        !self.is_opening() && self.progress.is_settled(Instant::now())
    }

    pub fn is_moving(&self) -> bool {
        !self.progress.is_settled(Instant::now()) || self.view.is_moving()
    }

    pub fn handle(&mut self, input: Input) {
        if input == Input::FocusLost || self.is_on_margin(input) {
            return self.close();
        }
        if matches!(input, Input::Assist(Assist::Focus(_))) {
            // Windows may refuse the keyboard; the control is marked all the same.
            let _has_focus = self.take_focus();
        }
        let Some(input) = self.translate(input) else {
            return;
        };
        match self.view.handle(input) {
            Response::Ignored => {}
            Response::Redraw => self.is_stale = true,
            Response::Close => self.close(),
        }
    }

    /// Takes a new look at once.
    pub fn restyle(&mut self, appearance: Appearance) {
        self.progress.set_motion(appearance.motion, Instant::now());
        self.view.set_motion(appearance.motion);
        if self.theme != appearance.theme {
            self.theme = appearance.theme;
            self.is_stale = true;
        }
        self.is_stale |= self.text_scale != appearance.text_scale;
        self.text_scale = appearance.text_scale;
    }

    /// Takes another picture, or none.
    pub fn set_backdrop(&mut self, backdrop: Option<&Rc<Backdrop>>) {
        if self.backdrop.as_ref().map(Rc::as_ptr) != backdrop.map(Rc::as_ptr) {
            self.backdrop = backdrop.cloned();
            self.is_stale = true;
        }
    }

    /// Lets the view take what the workers reported.
    pub fn refresh(&mut self) {
        self.is_stale |= self.view.refresh();
    }

    /// Redraws what changed and shows the panel as it is at `now`.
    pub fn animate(&mut self, now: Instant) -> Result<()> {
        // Asked first, so that the last step of a move is drawn too.
        let is_moving = self.view.is_moving();
        let progress = self.progress.sample(now).position;
        let has_grown = self.placement.covers_pill() && self.drawn != Some(progress);
        if self.is_stale || is_moving || self.was_moving || has_grown {
            self.fit()?;
            self.draw_body(progress)?;
            self.drawn = Some(progress);
            self.is_stale = false;
            self.was_moving = is_moving;
        }
        self.body.set_pose(self.placement.pose(progress))
    }

    /// Follows a view that became taller or shorter, and the size of the texts.
    // shortcut: the size changes at once, extend with the calm spring when a panel has pages.
    fn fit(&mut self) -> Result<()> {
        let (placement, scale) = self.origin.placement(self.view.size(), self.text_scale);
        if placement == self.placement {
            return Ok(());
        }
        self.placement = placement;
        self.body.place(placement.body, scale)?;
        self.settle_order();
        Ok(())
    }

    /// A press on the shadow is a press beside the panel.
    fn is_on_margin(&self, input: Input) -> bool {
        let Input::Press { x, y } = input else {
            return false;
        };
        let at = Point::from_pixels(x, y, self.body.scale());
        !at.is_in(self.placement.area())
    }

    fn translate(&self, input: Input) -> Option<ViewInput> {
        let translated = match input {
            Input::Move { x, y } => ViewInput::Point(self.point(x, y)),
            Input::Leave => ViewInput::Leave,
            Input::Press { x, y } => ViewInput::Press(self.point(x, y)),
            Input::Release { x, y, button } => ViewInput::Release(self.point(x, y), button),
            Input::Wheel { x, y, steps, .. } => ViewInput::Wheel(self.point(x, y), steps),
            Input::Key(press) => ViewInput::Key(press),
            Input::Text(character) => ViewInput::Type(character),
            Input::Assist(assist) => ViewInput::Assist(assist),
            Input::FocusLost | Input::DisplayChanged | Input::ReservationMoved => return None,
        };
        Some(translated)
    }

    /// Converts real pixels of the window to the coordinates of the view.
    fn point(&self, x: i32, y: i32) -> Point {
        let point = Point::from_pixels(x, y, self.body.scale());
        Point {
            x: point.x - MARGIN,
            y: point.y - MARGIN,
        }
    }

    fn draw_body(&mut self, progress: f64) -> Result<()> {
        let (view, theme) = (&mut self.view, self.theme);
        let shape = self.placement.shape(progress, theme.body_radius);
        let (area, radius) = (shape.area, shape.radius);
        let backdrop = self.backdrop.as_deref();
        self.body.draw(|canvas| {
            if let Some(backdrop) = backdrop {
                backdrop.draw(canvas, area)?;
            }
            theme.draw_ground(canvas, area, radius)?;
            canvas.faded(shape.opacity, |canvas| {
                canvas.shifted(MARGIN, MARGIN + shape.sink, |canvas| {
                    view.draw(canvas, theme)
                })
            })
        })?;
        self.body.set_clip(area, radius)?;
        self.body.set_glass(theme.glass(area), radius)?;
        let place = Place {
            left: MARGIN,
            top: MARGIN,
            scale: self.body.scale(),
        };
        if let Some(tree) = self.view.tree(place) {
            self.body.publish(tree);
        }
        Ok(())
    }
}
