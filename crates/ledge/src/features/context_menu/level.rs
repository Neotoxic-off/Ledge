//! One menu on the screen: the first one or a submenu.

mod keys;
mod reading;

use std::time::{Duration, Instant};

use ledge_core::{
    spring::{Purpose, Spring},
    tokens::Dip,
};
use ledge_win::{
    Result,
    automation::NodeId,
    canvas::{Image, Painter, Rect},
    explorer::EntryState,
    monitors::Monitor,
    surface::{Bounds, Compositor, Surface, SurfaceId},
};

use super::{
    aim::Pixel,
    paint::{areas_from, draw_row, height_of, images_of, width_of},
    placement::{Anchor, Placement, place, visible_part},
    rows::{Act, Entry, Row},
};
use crate::{
    bar::to_pixels,
    panel::{Appearance, to_single},
    ui::{Attention, Point, Scroll, Theme, Ui, draw_hover, to_dip},
};

const NAME: &str = "Right-click menu";
pub const PADDING: f32 = 6.0;
const RADIUS: f32 = 12.0;
const ROW_RADIUS: f32 = 6.0;
pub const LINE: f32 = 1.0;
/// The menu is complete after this, whatever its spring says.
const LONGEST_OPENING: Duration = Duration::from_millis(140);

/// What a menu needs to be drawn.
pub struct Stage<'app> {
    pub compositor: &'app Compositor,
    pub painter: &'app Painter,
    pub appearance: Appearance,
}

/// How the user chooses a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Means {
    Pointer,
    Keyboard,
}

pub struct Level {
    surface: Surface,
    rows: Vec<Row>,
    /// The icon of each row, on the graphics card.
    images: Vec<Option<Image>>,
    placement: Placement,
    screen: Bounds,
    scroll: Scroll,
    selected: Option<usize>,
    means: Means,
    /// The row of the previous menu that opened this one.
    pub opener: Option<usize>,
    progress: Spring,
    opened: Instant,
    is_stale: bool,
    /// The number of each row for screen readers. Empty while none listens.
    ids: Vec<NodeId>,
}

impl Level {
    pub fn open(
        stage: &Stage<'_>,
        monitor: &Monitor,
        anchor: Anchor,
        rows: Vec<Row>,
    ) -> Result<Self> {
        let scale = monitor.scale;
        let width = width_of(&rows, stage.painter)?;
        let height = height_of(&rows) + 2.0 * PADDING;
        let size = (to_pixels(width, scale), to_pixels(height, scale));
        let placement = place(anchor, size, monitor.bounds);
        let now = Instant::now();
        let mut progress = Spring::new(0.0, stage.appearance.motion, now).with_travel(Dip(height));
        // Without a bounce, like everything that closes.
        progress.retarget_for(Purpose::Close, 1.0, now);
        let mut level = Self {
            surface: stage.compositor.surface(NAME, placement.bounds, scale)?,
            images: images_of(&rows, stage.painter),
            rows,
            placement,
            screen: monitor.bounds,
            scroll: Scroll::default(),
            selected: None,
            means: Means::Pointer,
            opener: None,
            progress,
            opened: now,
            is_stale: true,
            ids: Vec::new(),
        };
        level.animate(stage)?;
        level.surface.set_visible(true);
        Ok(level)
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    pub const fn bounds(&self) -> Bounds {
        self.placement.bounds
    }

    #[must_use]
    pub fn take_focus(&self) -> bool {
        self.surface.focus()
    }

    /// Shows other rows. The menu keeps its place and its width, so that no row moves under the
    /// pointer; it only grows down, as far as the screen allows.
    pub fn replace(&mut self, stage: &Stage<'_>, rows: Vec<Row>) -> Result<()> {
        let scale = self.surface.scale();
        let bounds = self.placement.bounds;
        let bottom = self.screen.y.saturating_add_unsigned(self.screen.height);
        let height = to_pixels(height_of(&rows) + 2.0 * PADDING, scale);
        self.placement.bounds.height = height.min(bottom.abs_diff(bounds.y));
        self.surface.place(self.placement.bounds, scale)?;
        self.images = images_of(&rows, stage.painter);
        self.rows = rows;
        self.is_stale = true;
        Ok(())
    }

    /// Returns true while the menu is opening.
    pub fn animate(&mut self, stage: &Stage<'_>) -> Result<bool> {
        if self.is_stale {
            self.is_stale = self.draw(stage.appearance.theme)?;
        }
        let now = Instant::now();
        let is_open = self.progress.is_settled(now) || self.opened.elapsed() >= LONGEST_OPENING;
        let progress = if is_open {
            1.0
        } else {
            to_single(self.progress.sample(now).position).clamp(0.0, 1.0)
        };
        let area = visible_part(self.size(), self.placement.corner, progress);
        let radius = RADIUS.min(area.height / 2.0);
        self.surface.set_clip(area, radius)?;
        let sheet = stage.appearance.theme.glass(area);
        self.surface.set_glass(sheet, radius)?;
        Ok(!is_open || self.is_stale)
    }

    pub fn entry(&self, row: usize) -> Option<&Entry> {
        match self.rows.get(row) {
            Some(Row::Entry(entry)) => Some(entry),
            Some(Row::Separator) | None => None,
        }
    }

    /// The act of a row that can be chosen.
    pub fn act(&self, row: usize) -> Option<Act> {
        self.entry(row)
            .filter(|entry| entry.state != EntryState::Disabled)
            .map(|entry| entry.act)
    }

    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, row: Option<usize>, means: Means) {
        self.is_stale |= (self.selected, self.means) != (row, means);
        self.selected = row;
        self.means = means;
    }

    pub fn turn_wheel(&mut self, steps: f32) {
        self.is_stale |= self.scroll.turn(steps);
    }

    /// The row under a point of the window, in real pixels.
    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        let point = Point::from_pixels(x, y, self.surface.scale());
        if !point.is_in(self.list_area()) {
            return None;
        }
        self.areas()
            .position(|area| point.is_in(area))
            .filter(|&row| self.entry(row).is_some())
    }

    /// A point of the window on the screen.
    pub const fn on_screen(&self, x: i32, y: i32) -> Pixel {
        let bounds = self.placement.bounds;
        Pixel {
            x: bounds.x.saturating_add(x),
            y: bounds.y.saturating_add(y),
        }
    }

    /// Where a submenu of this row opens from.
    pub fn anchor_of(&self, row: usize) -> Option<Anchor> {
        let scale = self.surface.scale();
        let bounds = self.placement.bounds;
        let area = self.areas().nth(row)?;
        // The first row of the submenu lines up with its opener.
        let top = to_pixels((area.y - PADDING).max(0.0), scale);
        Some(Anchor::Row(Bounds {
            y: bounds.y.saturating_add_unsigned(top),
            height: to_pixels(area.height + 2.0 * PADDING, scale),
            ..bounds
        }))
    }

    fn size(&self) -> (f32, f32) {
        let scale = self.surface.scale();
        let dip = |pixels: u32| to_dip(pixels.cast_signed(), scale);
        let bounds = self.placement.bounds;
        (dip(bounds.width), dip(bounds.height))
    }

    fn list_area(&self) -> Rect {
        let (width, height) = self.size();
        Rect::new(0.0, 0.0, width, height).inset(PADDING)
    }

    /// The place of each row in the window, scrolled.
    fn areas(&self) -> impl Iterator<Item = Rect> + '_ {
        let list = self.list_area();
        let top = Rect::new(
            list.x,
            list.y - self.scroll.offset(),
            list.width,
            list.height,
        );
        areas_from(&self.rows, top)
    }

    /// Returns true when it must be drawn again: the list scrolled to the selected row.
    fn draw(&mut self, theme: Theme) -> Result<bool> {
        let (width, height) = self.size();
        let list = self.list_area();
        let attention = Attention {
            pointer: None,
            focus: self.selected,
            shows_focus: self.means == Means::Keyboard,
        };
        let (rows, images, selected) = (&self.rows, &self.images, self.selected);
        let scroll = &mut self.scroll;
        let mut must_repeat = false;
        let mut read = None;
        self.surface.draw(|canvas| {
            let whole = Rect::new(0.0, 0.0, width, height);
            canvas.fill(whole, RADIUS, theme.background);
            canvas.stroke(whole, RADIUS, LINE, theme.border);
            let round = Theme {
                control_radius: ROW_RADIUS,
                ..theme
            };
            let mut ui = Ui::new(canvas, round, attention);
            ui.scrolled(list, height_of(rows), scroll, |ui, content| {
                let areas = areas_from(rows, content);
                for (index, ((row, image), area)) in rows.iter().zip(images).zip(areas).enumerate()
                {
                    if selected == Some(index) {
                        draw_hover(ui.canvas, theme, area, ROW_RADIUS);
                    }
                    draw_row(ui, row, image.as_ref(), (index, area))?;
                }
                Ok(())
            })?;
            must_repeat = ui.must_repeat();
            read = canvas.take_heard().map(|heard| (ui.into_controls(), heard));
            Ok(())
        })?;
        if let Some((controls, heard)) = read {
            self.publish(&controls, &heard);
        }
        Ok(must_repeat)
    }
}
