//! The window of the switcher: live pictures with their titles.

mod measures;

use ledge_core::{
    identity::MonitorId,
    settings::{AltTabStyle, Look},
};
use ledge_win::{
    Result,
    automation::{Assist, Frame},
    canvas::{Align, Heard, Rect, whole_pixels},
    ease_of_access,
    surface::{Bounds, Button, Compositor, Input, Surface, SurfaceId},
    thumbnails::{Thumbnail, ThumbnailOpacity},
    windows_list::WindowInfo,
};

use super::{
    card::{Shown, draw_card},
    layout::{Extent, Mark, Plan, Scene, plan},
};
use crate::{
    features::{
        PanelKind,
        placement::{AppIcons, Display, IconsVersion, caption, display_of, displays},
    },
    panel::Appearance,
    ui::{
        Attention, Control, Place, Point, TextRole, Ui, control_at, control_with_id, to_dip, tree,
    },
};
use measures::{corner_of, place_of, ratio_of, room_on, to_view};

const DIMMED: ThumbnailOpacity = ThumbnailOpacity(115);
const HIDDEN: ThumbnailOpacity = ThumbnailOpacity(0);
type Controls = Vec<Control<usize>>;

/// What the user did with the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    Redraw,
    /// The position of a window in the list.
    Choose(usize),
}

pub struct Board {
    /// Dropped before the surface that shows them.
    pictures: Vec<Option<Thumbnail>>,
    surface: Surface,
    display: Display,
    screens: Vec<Rect>,
    places: Vec<Rect>,
    ratios: Vec<f32>,
    controls: Controls,
    pointer: Option<Point>,
    icons: IconsVersion,
    /// The window that screen readers have heard of.
    announced: Option<usize>,
}

impl Board {
    /// Prepares the pictures on the screen of the first window. Nothing shows before `draw`.
    /// `None` while no screen is connected.
    pub fn open(compositor: &Compositor, windows: &[WindowInfo]) -> Result<Option<Self>> {
        let displays = displays();
        let monitor = windows.first().and_then(|window| window.monitor.clone());
        let monitor = MonitorId(monitor.unwrap_or_default());
        let Some(mut display) = display_of(&displays, &monitor).cloned() else {
            return Ok(None);
        };
        let area = display.screen.work_area;
        display.scale *= ease_of_access::read()?
            .text_scale
            .at_most(room_on(&display));
        let surface = compositor.surface("Ledge windows", corner_of(area), display.scale)?;
        // The last picture prepared is in front.
        let mut pictures: Vec<Option<Thumbnail>> = windows
            .iter()
            .rev()
            .map(|window| Thumbnail::new(&surface, window.id).ok())
            .collect();
        pictures.reverse();
        Ok(Some(Self {
            ratios: pictures
                .iter()
                .map(|picture| ratio_of(picture.as_ref()))
                .collect(),
            screens: displays
                .iter()
                .map(|one| to_view(one.screen.work_area))
                .collect(),
            places: windows.iter().map(place_of).collect(),
            pictures,
            surface,
            display,
            controls: Vec::new(),
            pointer: None,
            icons: IconsVersion::default(),
            announced: None,
        }))
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    pub fn is_outdated(&self, icons: &AppIcons) -> bool {
        icons.version() != self.icons
    }

    pub fn draw(
        &mut self,
        (windows, selected): (&[WindowInfo], usize),
        (style, look): (AltTabStyle, &Look),
        icons: &AppIcons,
    ) -> Result<()> {
        let scene = Scene {
            ratios: &self.ratios,
            selected,
            space: self.space(),
            screens: &self.screens,
            places: &self.places,
        };
        let Some(plan) = plan(style, &scene) else {
            return Ok(());
        };
        if style == AltTabStyle::Atlas
            && let Some((picture, window)) =
                self.pictures.get_mut(selected).zip(windows.get(selected))
        {
            // Only a new picture goes in front of the others.
            *picture = Thumbnail::new(&self.surface, window.id).ok();
        }
        self.icons = icons.version();
        self.surface
            .place(self.centred(plan.size), self.display.scale)?;
        self.draw_plan(&plan, (windows, selected), look, icons)?;
        self.show_pictures(&plan, selected);
        self.surface.set_visible(true);
        if self.announced != Some(selected)
            && let Some(window) = windows.get(selected)
        {
            self.surface.announce(&caption(window));
            self.announced = Some(selected);
        }
        Ok(())
    }

    pub fn handle(&mut self, input: Input) -> Answer {
        let scale = self.surface.scale();
        match input {
            Input::Move { x, y } => self.point_at(Some(Point::from_pixels(x, y, scale))),
            Input::Leave => self.point_at(None),
            Input::Release {
                x,
                y,
                button: Button::Left,
            } => control_at(&self.controls, Point::from_pixels(x, y, scale))
                .map_or(Answer::Nothing, |index| {
                    Answer::Choose(self.controls[index].action)
                }),
            Input::Assist(Assist::Use(id)) => control_with_id(&self.controls, id)
                .map_or(Answer::Nothing, |index| {
                    Answer::Choose(self.controls[index].action)
                }),
            Input::Assist(Assist::Listen) => Answer::Redraw,
            _ => Answer::Nothing,
        }
    }

    fn point_at(&mut self, point: Option<Point>) -> Answer {
        let control = |place: Option<Point>| place.and_then(|at| control_at(&self.controls, at));
        let has_moved = control(self.pointer) != control(point);
        self.pointer = point;
        if has_moved {
            Answer::Redraw
        } else {
            Answer::Nothing
        }
    }

    fn space(&self) -> Extent {
        let area = self.display.screen.work_area;
        Extent {
            width: to_dip(area.width, self.display.scale),
            height: to_dip(area.height, self.display.scale),
        }
    }

    fn centred(&self, size: Extent) -> Bounds {
        let area = self.display.screen.work_area;
        let pixels = |length: f32| whole_pixels(length * self.display.scale);
        let (width, height) = (pixels(size.width), pixels(size.height));
        let middle = |start: i32, whole: i32, part: u32| {
            start + (whole - i32::try_from(part).unwrap_or(whole)) / 2
        };
        Bounds {
            x: middle(area.x, area.width, width),
            y: middle(area.y, area.height, height),
            width,
            height,
        }
    }

    fn draw_plan(
        &mut self,
        plan: &Plan,
        (windows, selected): (&[WindowInfo], usize),
        look: &Look,
        icons: &AppIcons,
    ) -> Result<()> {
        let theme = Appearance::new(look, PanelKind::AltTab, ease_of_access::read()?).theme;
        let attention = Attention {
            pointer: self.pointer,
            focus: None,
            shows_focus: false,
        };
        let whole = Rect::new(0.0, 0.0, plan.size.width, plan.size.height);
        let (pictures, controls) = (&self.pictures, &mut self.controls);
        let mut heard = None;
        self.surface.draw(|canvas| {
            canvas.fill(whole, theme.body_radius, theme.background);
            let mut ui = Ui::new(canvas, theme, attention);
            for card in &plan.cards {
                if let Some(window) = windows.get(card.window) {
                    let has_picture = matches!(pictures.get(card.window), Some(Some(_)));
                    let shown = Shown {
                        window,
                        is_selected: card.window == selected,
                        has_picture,
                    };
                    draw_card(&mut ui, card, &shown, icons)?;
                }
            }
            if let Some((area, window)) = plan.headline.zip(windows.get(selected)) {
                let style = TextRole::Title.style(theme.text, Align::Center);
                canvas.text(&caption(window), area, &style)?;
            }
            *controls = ui.into_controls();
            heard = canvas.take_heard();
            Ok(())
        })?;
        self.surface
            .set_glass(theme.glass(whole), theme.body_radius)?;
        if let Some(heard) = heard {
            self.publish(&heard);
        }
        Ok(())
    }

    fn publish(&self, heard: &Heard) {
        let place = Place::whole(self.surface.scale());
        // Alt+Tab never takes the keyboard: the selected window is announced instead.
        let tree = tree(Frame::List, &self.controls, None, heard, place);
        self.surface.publish(tree);
    }

    /// Places the live pictures. Those that the plan leaves out disappear.
    fn show_pictures(&self, plan: &Plan, selected: usize) {
        for (window, picture) in self.pictures.iter().enumerate() {
            let Some(picture) = picture else {
                continue;
            };
            let card = plan.cards.iter().find(|card| card.window == window);
            let area = card.and_then(|card| card.picture);
            let is_dimmed =
                card.is_some_and(|card| card.mark == Mark::Outline) && window != selected;
            let opacity = match area {
                None => HIDDEN,
                Some(_) if is_dimmed => DIMMED,
                Some(_) => ThumbnailOpacity::FULL,
            };
            let area = area.unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
            // A window that closed meanwhile leaves an empty place.
            let _is_shown = picture.show(area, self.surface.scale(), opacity);
        }
    }
}
