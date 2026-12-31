//! The tabs of a group of windows, on a slim sheet above it.

use ledge_core::{geometry, identity::AppId};
use ledge_win::{
    Result,
    canvas::{Canvas, Rect},
    surface::{Bounds, Button, Compositor, Input, Surface, SurfaceId},
    windows_list::{self, WindowId},
};

use super::{Board, Place, Tiling, board::pixels, open_windows, stands};
use crate::{
    features::placement::{AppIcons, IconsVersion, to_bounds},
    ui::{Attention, Control, Point, Slot, TextRole, Theme, Ui, control_at, to_dip},
};

const HEIGHT: i32 = 32;
/// Between the tabs and the window.
const SPACE: i32 = 4;
const PADDING: f32 = 4.0;
const WIDEST_TAB: f32 = 240.0;
const TAB_GAP: f32 = 4.0;
const ICON: f32 = 16.0;
const ICON_SPACE: f32 = 8.0;

/// The tabs of one group, as they should be on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct TabStrip {
    area: geometry::Rect,
    scale: f32,
    tabs: Vec<Tab>,
    /// The window in front of its group.
    shown: WindowId,
    /// When the group comes to the front, its tabs come with it.
    is_active: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Tab {
    window: WindowId,
    title: String,
    app: Option<AppId>,
}

/// The room that the tabs take above the windows of a place, in real pixels.
pub(super) fn strip_height(place: &Place, scale: f32) -> i32 {
    if place.is_group() {
        pixels(HEIGHT + SPACE, scale)
    } else {
        0
    }
}

impl Tiling {
    /// The tabs of the groups on the screens now.
    pub fn tab_strips(&self) -> Vec<TabStrip> {
        let boards = self.boards.borrow();
        let grouped = boards.iter().filter(|board| has_groups(board));
        grouped.flat_map(|board| self.strips_of(board)).collect()
    }

    fn strips_of(&self, board: &Board) -> Vec<TabStrip> {
        let waiting = self.room(board).waiting(&self.fitted(board));
        let active = windows_list::foreground();
        let places = board.places.iter().zip(self.zones(board)).enumerate();
        places
            .filter(|(index, (place, _))| {
                place.is_group() && !waiting.contains(index) && stands(place.shown().window)
            })
            .map(|(_, (place, zone))| TabStrip {
                area: geometry::Rect {
                    height: pixels(HEIGHT, board.display.scale),
                    ..zone
                },
                scale: board.display.scale,
                tabs: tabs_of(place),
                shown: place.shown().window,
                is_active: active == Some(place.shown().window),
            })
            .collect()
    }

    /// The titles on the tabs follow those of the windows.
    pub(super) fn refresh_titles(&self) {
        let mut boards = self.boards.borrow_mut();
        if !boards.iter().any(has_groups) {
            return;
        }
        let windows = open_windows();
        for board in boards.iter_mut() {
            board.rename(&windows);
        }
    }
}

fn has_groups(board: &Board) -> bool {
    board.places.iter().any(Place::is_group)
}

fn tabs_of(place: &Place) -> Vec<Tab> {
    let tiles = place.items().iter();
    tiles
        .map(|tile| Tab {
            window: tile.window,
            title: tile.title.clone(),
            app: tile.app.clone(),
        })
        .collect()
}

/// The sheets on the screens.
#[derive(Default)]
pub struct TabStrips(Vec<Sheet>);

struct Sheet {
    surface: Surface,
    strip: TabStrip,
    look: (Theme, IconsVersion),
    pointer: Option<Point>,
    controls: Vec<Control<WindowId>>,
    is_stale: bool,
}

impl TabStrips {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.0.iter().any(|sheet| sheet.surface.id() == surface)
    }

    /// Shows these strips and no other.
    pub fn follow(
        &mut self,
        compositor: &Compositor,
        strips: Vec<TabStrip>,
        (theme, icons): (Theme, &AppIcons),
    ) -> Result<()> {
        self.0.truncate(strips.len());
        let look = (theme, icons.version());
        for (index, strip) in strips.into_iter().enumerate() {
            match self.0.get_mut(index) {
                Some(sheet) => sheet.follow(strip, look)?,
                None => self.0.push(Sheet::open(compositor, strip, look)?),
            }
        }
        for sheet in self.0.iter_mut().filter(|sheet| sheet.is_stale) {
            sheet.draw(icons)?;
        }
        Ok(())
    }

    /// Returns the window of the tab that the user clicked.
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> Option<WindowId> {
        let sheet = self
            .0
            .iter_mut()
            .find(|sheet| sheet.surface.id() == surface)?;
        let scale = sheet.surface.scale();
        match input {
            Input::Move { x, y } => sheet.point_at(Some(Point::from_pixels(x, y, scale))),
            Input::Leave => sheet.point_at(None),
            Input::Release {
                x,
                y,
                button: Button::Left,
            } => {
                let index = control_at(&sheet.controls, Point::from_pixels(x, y, scale))?;
                return sheet.controls.get(index).map(|control| control.action);
            }
            _ => {}
        }
        None
    }
}

impl Sheet {
    fn open(compositor: &Compositor, strip: TabStrip, look: (Theme, IconsVersion)) -> Result<Self> {
        let surface = compositor.surface("Ledge tabs", to_bounds(strip.area), strip.scale)?;
        // Without its window, which has just closed, the sheet leaves at the next look.
        let _is_behind = surface.go_behind(strip.shown);
        Ok(Self {
            surface,
            strip,
            look,
            pointer: None,
            controls: Vec::new(),
            is_stale: true,
        })
    }

    fn follow(&mut self, strip: TabStrip, look: (Theme, IconsVersion)) -> Result<()> {
        if self.strip == strip && self.look == look {
            return Ok(());
        }
        let bounds = to_bounds(strip.area);
        if self.surface.bounds() != bounds || self.strip.scale.to_bits() != strip.scale.to_bits() {
            self.surface.place(bounds, strip.scale)?;
        }
        let _is_behind = self.surface.go_behind(strip.shown);
        self.strip = strip;
        self.look = look;
        self.is_stale = true;
        Ok(())
    }

    fn point_at(&mut self, pointer: Option<Point>) {
        let at = |point: Option<Point>| point.and_then(|point| control_at(&self.controls, point));
        self.is_stale |= at(self.pointer) != at(pointer);
        self.pointer = pointer;
    }

    fn draw(&mut self, icons: &AppIcons) -> Result<()> {
        let (theme, _) = self.look;
        let area = area_of(self.surface.bounds(), self.surface.scale());
        let attention = Attention {
            pointer: self.pointer,
            ..Attention::default()
        };
        let strip = &self.strip;
        let mut controls = Vec::new();
        self.surface.draw(|canvas: &Canvas| {
            theme.draw_ground(canvas, area, theme.control_radius)?;
            let mut ui = Ui::new(canvas, theme, attention);
            for (tab, place) in strip.tabs.iter().zip(places(area, strip.tabs.len())) {
                draw_tab(&mut ui, (tab, tab.window == strip.shown), place, icons)?;
            }
            controls = ui.into_controls();
            Ok(())
        })?;
        self.controls = controls;
        self.surface
            .set_glass(theme.glass(area), theme.control_radius)?;
        self.surface.set_visible(true);
        self.is_stale = false;
        Ok(())
    }
}

fn draw_tab(
    ui: &mut Ui<'_, '_, WindowId>,
    (tab, is_shown): (&Tab, bool),
    place: Rect,
    icons: &AppIcons,
) -> Result<()> {
    let slot = Slot {
        area: place,
        name: &tab.title,
        action: tab.window,
    };
    if is_shown {
        ui.choice(slot, true);
    } else {
        ui.record_choice(slot, false);
    }
    let mut left = place.x + ICON_SPACE;
    if let Some(app) = &tab.app {
        let top = place.y + (place.height - ICON) / 2.0;
        icons.draw(ui, app, Rect::new(left, top, ICON, ICON))?;
        left += ICON + ICON_SPACE;
    }
    let width = place.right() - ICON_SPACE - left;
    if width < ICON {
        return Ok(());
    }
    let words = Rect::new(left, place.y, width, place.height);
    ui.text(&tab.title, words, TextRole::Label)
}

/// Tabs of the same width, from the left.
fn places(area: Rect, count: usize) -> impl Iterator<Item = Rect> {
    let inside = area.inset(PADDING);
    let parts = std::iter::repeat_n(1.0_f32, count).sum::<f32>().max(1.0);
    let step = ((inside.width + TAB_GAP) / parts).min(WIDEST_TAB);
    let width = (step - TAB_GAP).max(0.0);
    let mut left = inside.x;
    std::iter::repeat_with(move || {
        let place = Rect::new(left, inside.y, width, inside.height);
        left += step;
        place
    })
    .take(count)
}

fn area_of(bounds: Bounds, scale: f32) -> Rect {
    let length = |pixels: u32| to_dip(i32::try_from(pixels).unwrap_or(i32::MAX), scale);
    Rect::new(0.0, 0.0, length(bounds.width), length(bounds.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_share_the_sheet_and_do_not_grow_too_wide() {
        let widths = |width, count| -> Vec<f32> {
            let area = Rect::new(0.0, 0.0, width, 32.0);
            places(area, count)
                .map(|place| place.width.round())
                .collect()
        };
        assert_eq!(widths(408.0, 2), [198.0, 198.0]);
        assert_eq!(widths(2000.0, 1), [236.0]);
        assert_eq!(widths(10.0, 3), [0.0, 0.0, 0.0]);
    }
}
