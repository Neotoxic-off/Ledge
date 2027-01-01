//! One pill of the bar, in a clear window above its island of glass.

mod kind;
mod touch;
mod travel;

use std::time::Instant;

use ledge_core::spring::Motion;
use ledge_win::{
    Result,
    automation::{Assist, Audience, Frame, NodeId},
    canvas::{Canvas, Heard, Rect},
    keyboard::is_shift_down,
    monitors::Monitor,
    surface::{Bounds, Button, Compositor, Input, Pose, Surface, SurfaceId},
    tray::TrayButton,
};

use super::{
    apps::{Hops, Moment},
    content::{Content, PillAction},
    desktops::{Capsule, DesktopAction},
    layout::{self, BAR_HEIGHT, EDGE_GAP, SLOT_INSET, to_pixels},
    status::StatusAction,
    tooltip::Hint,
};
use crate::{
    desktop::AppKey,
    features::PanelKind,
    ui::{Attention, Control, Place, Point, Theme, Ui, control_at, control_with_id, tree},
};
pub use kind::PillKind;
pub use touch::Feel;
use touch::Touch;
use travel::Travel;

/// A pill that turns into a panel has lost its content after a quarter of the way.
const FADE: f32 = 4.0;
/// Same centre as the corners of the bar.
const RADIUS: f32 = layout::RADIUS - SLOT_INSET;
const LIGHT_ALPHA: f32 = 0.14;

pub struct Pill {
    pub kind: PillKind,
    surface: Surface,
    content: Option<Content>,
    theme: Option<Theme>,
    /// As they were last drawn.
    controls: Vec<Control<PillAction>>,
    pointer: Option<Point>,
    /// The control that has the keyboard.
    focus: Option<usize>,
    width: f32,
    /// Its panel is open.
    has_panel: bool,
    /// How far it has turned into its panel: 0 is a pill, 1 the panel.
    growth: Option<f32>,
    touch: Touch,
    hops: Hops,
    capsule: Capsule,
    motion: Motion,
    travel: Travel,
    is_visible: bool,
    is_stale: bool,
    /// Where the left button went down.
    pressed: Option<PillAction>,
}

impl Pill {
    pub fn open(compositor: &Compositor, kind: PillKind, monitor: &Monitor) -> Result<Self> {
        let hidden = Bounds {
            width: 1,
            height: 1,
            ..monitor.bounds
        };
        Ok(Self {
            kind,
            surface: compositor.surface(kind.name(), hidden, monitor.scale)?,
            content: None,
            theme: None,
            controls: Vec::new(),
            pointer: None,
            focus: None,
            width: 0.0,
            has_panel: false,
            growth: None,
            touch: Touch::new(Instant::now()),
            hops: Hops::default(),
            capsule: Capsule::default(),
            motion: Motion::Off,
            travel: Travel::AtRest,
            is_visible: false,
            is_stale: true,
            pressed: None,
        })
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    pub const fn content(&self) -> Option<&Content> {
        self.content.as_ref()
    }

    /// Takes the latest content and returns the width the pill needs, or `None` when it has
    /// nothing to show. It keeps its last content as long as a panel is attached to it.
    pub fn update(&mut self, latest: Option<Content>, theme: Theme) -> Result<Option<f32>> {
        let kept = || self.content.clone().filter(|_| self.has_panel);
        let Some(content) = latest.or_else(kept) else {
            self.hide();
            return Ok(None);
        };
        if self.content.as_ref() != Some(&content) || self.theme != Some(theme) {
            self.width = content.width(&self.surface)?;
            self.content = Some(content);
            self.theme = Some(theme);
            self.is_stale = true;
        }
        Ok(Some(self.width))
    }

    pub const fn has_content(&self) -> bool {
        self.content.is_some()
    }

    pub fn hide(&mut self) {
        if self.content.take().is_some() {
            self.surface.set_visible(false);
            self.controls.clear();
            self.travel = Travel::AtRest;
            self.capsule = Capsule::default();
            self.is_visible = false;
            // The same news is said again when it comes back.
            if self.surface.audience() == Audience::Present {
                self.publish(Heard::default());
            }
        }
    }

    pub const fn width(&self) -> f32 {
        self.width
    }

    pub const fn set_panel(&mut self, has_panel: bool) {
        self.has_panel = has_panel;
    }

    /// Its panel took its place.
    pub const fn is_grown(&self) -> bool {
        self.growth.is_some()
    }

    /// Its content leaves long before the panel is open.
    pub fn opacity(&self) -> f32 {
        let growth = self.growth.unwrap_or(0.0);
        FADE.mul_add(-growth, 1.0).clamp(0.0, 1.0)
    }

    /// Follows the panel that this pill turns into.
    pub fn grow(&mut self, growth: Option<f32>) -> Result<()> {
        if self.growth == growth {
            return Ok(());
        }
        let was_there = self.growth.is_some() && self.opacity() > 0.0;
        self.growth = growth;
        let is_there = self.opacity() > 0.0;
        if is_there && !was_there {
            // Its content fades in front of the panel.
            self.surface.raise()?;
        }
        self.surface.set_visible(self.is_visible && is_there);
        self.surface.set_pose(Pose {
            scale: 1.0,
            anchor: (0.0, 0.0),
            opacity: self.opacity(),
            shift: 0.0,
        })
    }

    /// The icon of this app hops until a window of the app is there.
    pub fn start_hopping(&mut self, app: AppKey) {
        self.hops.start(app, Instant::now());
    }

    fn has_window(content: Option<&Content>, key: &AppKey) -> bool {
        let Some(Content::Apps(shown)) = content else {
            return true;
        };
        let app = shown.apps.iter().find(|app| app.key == *key);
        app.is_none_or(|app| !app.windows.is_empty())
    }

    /// Draws what answers to the pointer. Returns true while it needs another frame.
    fn animate_touch(&mut self, now: Instant) -> Result<bool> {
        let content = self.content.as_ref();
        let was_hopping = !self.hops.is_empty();
        self.hops.update(now, |app| Self::has_window(content, app));
        let has_slid = self.capsule.has_moved(now);
        if self.is_visible && (self.touch.has_moved(now) || was_hopping || has_slid) {
            self.draw()?;
        }
        let is_settled = self.touch.is_settled(now) && self.capsule.is_settled(now);
        Ok(!is_settled || !self.hops.is_empty())
    }

    pub fn set_focus(&mut self, focus: Option<usize>) {
        self.is_stale |= self.focus != focus;
        self.focus = focus;
    }

    pub const fn control_count(&self) -> usize {
        self.controls.len()
    }

    /// Redraws the pill when needed and makes it visible. One that was already visible slides to its
    /// new place.
    pub fn show_at(
        &mut self,
        place: Bounds,
        scale: f32,
        (motion, now): (Motion, Instant),
    ) -> Result<()> {
        if self.motion != motion {
            self.motion = motion;
            self.touch.set_motion(motion, now);
            self.capsule.set_motion(motion, now);
        }
        if let Some(Content::Desktops(desktops)) = &self.content {
            self.capsule.follow(desktops.mark(), (motion, now));
        }
        // Room above and below for the icons that grow, and for a pointer against the edge of the screen.
        let margin = to_pixels(EDGE_GAP, scale);
        let place = Bounds {
            y: place.y.saturating_sub_unsigned(margin),
            height: place.height + 2 * margin,
            ..place
        };
        let current = self.surface.bounds();
        let left = self.next_left(place, scale, (motion, now));
        if current != (Bounds { x: left, ..place }) {
            let place = Bounds { x: left, ..place };
            if (current.y, current.height) == (place.y, place.height) {
                self.surface.place_in_order(place, scale)?;
            } else {
                self.surface.place(place, scale)?;
            }
            self.is_stale |= (current.width, current.height) != (place.width, place.height);
        }
        if self.is_stale {
            let heard = self.draw()?;
            self.surface.set_visible(self.opacity() > 0.0);
            // Screen readers ignore what a hidden window says.
            if let Some(heard) = heard {
                self.publish(heard);
            }
            self.is_visible = true;
            self.is_stale = false;
        }
        Ok(())
    }

    /// Where each control is on the screen, in real pixels.
    pub fn places(&self) -> impl Iterator<Item = (PillAction, Bounds)> + '_ {
        let (pill, scale) = (self.resting_place(), self.surface.scale());
        self.controls.iter().map(move |control| {
            let area = control.area;
            let place = Bounds {
                x: pill.x.saturating_add_unsigned(to_pixels(area.x, scale)),
                y: pill.y.saturating_add_unsigned(to_pixels(area.y, scale)),
                width: to_pixels(area.width, scale),
                height: to_pixels(area.height, scale),
            };
            (control.action, place)
        })
    }

    /// The control under the pointer, for the sheet that names it.
    pub fn hint(&self) -> Option<Hint> {
        let index = control_at(&self.controls, self.pointer?)?;
        let (_, place) = self.places().nth(index)?;
        let pill = self.resting_place();
        Some(Hint {
            name: self.controls.get(index)?.name.clone(),
            control: Bounds {
                y: pill.y,
                height: pill.height,
                ..place
            },
        })
    }

    fn release(&mut self, at: Point, button: Button) -> Option<PillAction> {
        self.touch.press(false, Instant::now());
        let released = self.action_at(at);
        let pressed = self.pressed.take();
        // The pill may have moved in between: another control must not be used.
        let is_meant = button != Button::Left || pressed == released;
        match on_click(released.filter(|_| is_meant), button) {
            Some(PillAction::ActivateApp(app)) if is_shift_down() => {
                Some(PillAction::NewInstance(app))
            }
            Some(PillAction::Status(StatusAction::ClickTray(key, TrayButton::Right)))
                if is_shift_down() =>
            {
                Some(PillAction::Status(StatusAction::TogglePin(key)))
            }
            action => action,
        }
    }

    /// Follows the pointer and returns what a click asks for.
    pub fn handle(&mut self, input: Input) -> Option<PillAction> {
        let scale = self.surface.scale();
        let point = |x, y| on_pill(Point::from_pixels(x, y, scale));
        match input {
            Input::Press { x, y, .. } => {
                self.pressed = self.action_at(point(x, y));
                self.touch.press(true, Instant::now());
            }
            Input::Move { x, y } => self.set_pointer(Some(point(x, y))),
            Input::Leave => self.set_pointer(None),
            Input::Release { x, y, button } => {
                return self.release(point(x, y), button);
            }
            Input::Wheel {
                x,
                y,
                steps,
                has_control,
            } => {
                return Some(match self.action_at(point(x, y)) {
                    Some(PillAction::ActivateApp(app)) if has_control => {
                        PillAction::ChangeVolume(app, steps)
                    }
                    Some(PillAction::TogglePanel(PanelKind::Languages)) => {
                        PillAction::TurnLanguage(steps)
                    }
                    _ if self.kind == PillKind::Desktops => {
                        PillAction::Desktops(DesktopAction::Turn(steps))
                    }
                    _ => PillAction::TurnVolume(steps),
                });
            }
            Input::Assist(Assist::Use(id)) => {
                return self.press(self.control_with_id(id)?, Button::Left);
            }
            Input::Assist(Assist::Listen) => self.is_stale = true,
            _ => {}
        }
        None
    }

    pub fn control_with_id(&self, id: NodeId) -> Option<usize> {
        control_with_id(&self.controls, id)
    }

    /// What the keyboard asks for on a control.
    pub fn press(&self, control: usize, button: Button) -> Option<PillAction> {
        let action = self.controls.get(control)?.action;
        on_click(Some(action), button)
    }

    pub fn action_at(&self, at: Point) -> Option<PillAction> {
        let index = control_at(&self.controls, at)?;
        Some(self.controls.get(index)?.action)
    }

    /// What the pointer is on.
    pub fn pointed(&self) -> Option<PillAction> {
        self.pointer.and_then(|at| self.action_at(at))
    }

    pub fn set_pointer(&mut self, pointer: Option<Point>) {
        let index = pointer.and_then(|at| control_at(&self.controls, at));
        let control = index.and_then(|index| self.controls.get(index));
        let area = control.map(|control| control.area);
        self.touch.point(pointer, area, Instant::now());
        self.pointer = pointer;
    }

    /// Returns what the pill says, when a screen reader listens.
    fn draw(&mut self) -> Result<Option<Heard>> {
        let (Some(content), Some(theme)) = (&self.content, self.theme) else {
            return Ok(None);
        };
        let (width, now) = (self.width, Instant::now());
        let moment = Moment {
            feel: self.touch.feel(now),
            hops: &self.hops,
            capsule: self.capsule.stretch(now),
            now,
        };
        // The light and the lens answer to the pointer.
        let attention = Attention {
            pointer: None,
            focus: self.focus,
            shows_focus: self.focus.is_some(),
        };
        let has_light = !matches!(self.pointed(), Some(PillAction::ActivateApp(_)));
        let controls = &mut self.controls;
        let mut heard = None;
        let area = Rect::new(0.0, 0.0, width, BAR_HEIGHT);
        self.surface.draw(|canvas| {
            canvas.shifted(0.0, EDGE_GAP, |canvas| {
                if has_light {
                    draw_light(canvas, theme, moment.feel.light(area, SLOT_INSET));
                }
                let round = Theme {
                    control_radius: RADIUS,
                    ..theme
                };
                let mut ui = Ui::new(canvas, round, attention);
                content.draw(&mut ui, width, moment)?;
                *controls = ui.into_controls();
                heard = canvas.take_heard();
                Ok(())
            })
        })?;
        Ok(heard)
    }

    fn publish(&self, mut heard: Heard) {
        if self.kind.is_news() {
            heard.alert = self.controls.first().map(|control| control.name.clone());
        }
        let place = Place {
            left: 0.0,
            top: EDGE_GAP,
            scale: self.surface.scale(),
        };
        let tree = tree(Frame::Bar, &self.controls, self.focus, &heard, place);
        self.surface.publish(tree);
    }
}

/// A point of the window, from the corner of the pill. Above and below the pill, it is still on the pill.
fn on_pill(at: Point) -> Point {
    let (first, last) = (SLOT_INSET + 1.0, BAR_HEIGHT - SLOT_INSET - 1.0);
    Point {
        y: (at.y - EDGE_GAP).clamp(first, last),
        ..at
    }
}

fn draw_light(canvas: &Canvas<'_>, theme: Theme, (area, strength): (Rect, f32)) {
    let color = theme.text.with_alpha(LIGHT_ALPHA * strength);
    canvas.fill(area, RADIUS, color);
}

/// What a click on a part of the pill asks for.
fn on_click(action: Option<PillAction>, button: Button) -> Option<PillAction> {
    match (action, button) {
        // The program of a tray icon wants every button.
        (Some(PillAction::Status(StatusAction::ClickTray(key, _))), _) => {
            let button = match button {
                Button::Left => TrayButton::Left,
                Button::Middle => TrayButton::Middle,
                Button::Right => TrayButton::Right,
            };
            Some(PillAction::Status(StatusAction::ClickTray(key, button)))
        }
        (_, Button::Left) => action,
        (Some(PillAction::ActivateApp(index)), Button::Right) => Some(PillAction::OpenMenu(index)),
        (Some(PillAction::ActivateApp(index)), Button::Middle) => {
            Some(PillAction::NewInstance(index))
        }
        (_, Button::Right) => Some(PillAction::OpenPillMenu),
        (_, Button::Middle) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_has_its_use_on_an_app() {
        let on_app = |button| on_click(Some(PillAction::ActivateApp(2)), button);
        assert_eq!(on_app(Button::Left), Some(PillAction::ActivateApp(2)));
        assert_eq!(on_app(Button::Middle), Some(PillAction::NewInstance(2)));
        assert_eq!(on_app(Button::Right), Some(PillAction::OpenMenu(2)));
        let menu = Some(PillAction::OpenPillMenu);
        assert_eq!(on_click(Some(PillAction::ToggleTray), Button::Right), menu);
        let on_desktop = |button| on_click(Some(PillAction::Desktops(DesktopAction::Add)), button);
        assert_eq!(on_desktop(Button::Right), menu);
        assert_eq!(on_desktop(Button::Middle), None);
        assert_eq!(on_click(None, Button::Right), menu);
        assert_eq!(on_click(None, Button::Middle), None);
    }
}
