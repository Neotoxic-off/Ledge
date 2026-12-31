//! The tiling panel: the layouts drawn with the shape of the screen and the windows it holds.

use std::rc::Rc;

use ledge_core::{
    geometry,
    identity::AppId,
    tiling::{Gap, Gaps, Layout},
};
use ledge_win::{
    Result,
    canvas::{Align, Rect, whole_pixels},
    monitors::MonitorRole,
};

use super::{Overview, Sharing, Tiling, active_monitor, board::scaled};
use crate::{
    features::placement::{AppIcons, Display, IconsVersion, displays},
    panel::{PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Rows, Slot, TextRole, Ui, to_dip},
};

const WIDTH: f32 = 440.0;
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const SCREEN_TAB: f32 = 72.0;
const CELL: f32 = 128.0;
const CELL_GAP: f32 = 12.0;
const ROW_GAP: f32 = 8.0;
const LONG_SIDE: f32 = 128.0;
const SHORT_SIDE: f32 = 72.0;
const LAYOUTS_PER_ROW: usize = 3;
const PICTURE_INSET: f32 = 6.0;
/// Between two zones of a picture, where the real gap would not be seen.
const PICTURE_GAP: f32 = 2.0;
const ZONE_RADIUS: f32 = 2.0;
const ZONE_ALPHA: f32 = 0.16;
const ICON: f32 = 18.0;
const SLIDER: f32 = 40.0;
const NOTES: f32 = 36.0;
/// Under the picture of a layout.
const NAME: f32 = 20.0;
const KEYS: f32 = 20.0;
const BUTTON: f32 = 44.0;
const BUTTON_WIDTH: f32 = 128.0;
/// Windows drawn when the screen has none.
const EXAMPLE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingAction {
    /// The position of the screen in the list.
    Screen(usize),
    Layout(Layout),
    /// Between the windows.
    Gap,
    /// Around them.
    OuterGap,
    Undo,
    Arrange,
}

pub struct TilingView {
    tiling: Rc<Tiling>,
    icons: Rc<AppIcons>,
    preferences: Rc<Preferences>,
    displays: Vec<Display>,
    /// The position of the screen shown.
    screen: usize,
    chosen: Layout,
    overview: Overview,
    icons_version: IconsVersion,
}

impl TilingView {
    /// `None` while no screen is connected.
    pub fn new(
        tiling: Rc<Tiling>,
        icons: Rc<AppIcons>,
        preferences: Rc<Preferences>,
    ) -> Option<Self> {
        tiling.forget_closed();
        let displays = displays();
        let active = active_monitor();
        let screen = displays
            .iter()
            .position(|display| Some(&display.screen.monitor) == active.as_ref())
            .unwrap_or(0);
        let overview = tiling.overview(displays.get(screen)?);
        Some(Self {
            icons_version: icons.version(),
            chosen: overview.layout,
            tiling,
            icons,
            preferences,
            displays,
            screen,
            overview,
        })
    }

    fn display(&self) -> &Display {
        &self.displays[self.screen]
    }

    fn show_screen(&mut self, screen: usize) {
        self.screen = screen;
        self.overview = self.tiling.overview(self.display());
        self.chosen = self.overview.layout;
    }

    /// The size of the picture of the screen.
    fn picture(&self) -> (f32, f32) {
        if self.display().screen.work_area.is_portrait() {
            (SHORT_SIDE, LONG_SIDE)
        } else {
            (LONG_SIDE, SHORT_SIDE)
        }
    }

    fn change_gap(&self, gap: fn(&mut Gaps) -> &mut Gap, gesture: Gesture) -> Response {
        let limit = small(Gap::MAX.0);
        let current = small(gap(&mut self.preferences.get().tiling_gaps.clone()).0);
        let wanted = match gesture {
            Gesture::Slide(value) => value * limit,
            Gesture::Step(steps) => current + steps,
            _ => return Response::Ignored,
        };
        let pixels = i32::try_from(whole_pixels(wanted.min(limit))).unwrap_or(0);
        self.preferences
            .change(|settings| *gap(&mut settings.tiling_gaps) = Gap(pixels));
        Response::Redraw
    }

    fn draw_header(&self, ui: &mut Ui<'_, '_, TilingAction>, row: Rect) -> Result<()> {
        ui.text("Tiling", row, TextRole::BodyStrong)?;
        if self.displays.len() < 2 {
            return Ok(());
        }
        let tabs = std::iter::repeat_n(SCREEN_TAB, self.displays.len()).sum::<f32>();
        let mut left = row.right() - tabs;
        for (index, display) in self.displays.iter().enumerate() {
            let slot = Slot {
                area: Rect::new(left, row.y, SCREEN_TAB, row.height),
                name: screen_name(display, &self.displays),
                action: TilingAction::Screen(index),
            };
            ui.segment(slot, index == self.screen)?;
            left += SCREEN_TAB;
        }
        Ok(())
    }

    fn draw_layouts(
        &self,
        ui: &mut Ui<'_, '_, TilingAction>,
        row: Rect,
        layouts: &[Layout],
    ) -> Result<()> {
        let (width, height) = self.picture();
        let mut left = row.x;
        for &layout in layouts {
            let cell = left;
            let picture = Rect::new(cell + (CELL - width) / 2.0, row.y, width, height);
            left += CELL + CELL_GAP;
            let slot = Slot {
                area: picture,
                name: layout.label(),
                action: TilingAction::Layout(layout),
            };
            ui.choice(slot, self.looks_chosen(layout));
            self.draw_zones(ui, picture.inset(PICTURE_INSET), layout)?;
            let name = Rect::new(cell, picture.bottom(), CELL, NAME);
            ui.note(layout.label(), name, Align::Center)?;
        }
        Ok(())
    }

    fn window_count(&self) -> usize {
        match self.overview.apps.len() {
            0 => EXAMPLE,
            count => count,
        }
    }

    fn layouts(&self) -> Vec<Layout> {
        Layout::distinct(self.window_count(), self.display().screen.work_area)
    }

    /// The layout in use may look like another one, which is then shown instead of it.
    fn looks_chosen(&self, layout: Layout) -> bool {
        let area = self.display().screen.work_area;
        let zones = |one: Layout| one.arrange(self.window_count(), area, Gaps::default());
        zones(layout) == zones(self.chosen)
    }

    fn draw_zones(&self, ui: &Ui<'_, '_, TilingAction>, area: Rect, layout: Layout) -> Result<()> {
        let real = self.display().screen.work_area;
        // Real pixels per unit of the picture.
        let ratio = to_dip(real.width, area.width.max(1.0));
        let gaps = self.preferences.get().tiling_gaps;
        let visible = i32::try_from(whole_pixels(ratio * PICTURE_GAP)).unwrap_or(0);
        let apps = &self.overview.apps;
        let whole = geometry::Rect::new(0, 0, real.width, real.height);
        let seen = |gap: Gap| Gap(scaled(gap, self.display().scale).0.max(visible));
        let gaps = Gaps {
            inner: seen(gaps.inner),
            outer: seen(gaps.outer),
        };
        let zones = layout.arrange(self.window_count(), whole, gaps);
        for (index, zone) in zones.iter().enumerate() {
            // Behind the window before it.
            if zones[..index].contains(zone) {
                continue;
            }
            let place = Rect::new(
                area.x + to_dip(zone.x, ratio),
                area.y + to_dip(zone.y, ratio),
                to_dip(zone.width, ratio),
                to_dip(zone.height, ratio),
            );
            let fill = ui.theme.text.with_alpha(ZONE_ALPHA);
            ui.canvas.fill(place, ZONE_RADIUS, fill);
            if let Some(Some(app)) = apps.get(index) {
                self.draw_icon(ui, app, place)?;
            }
        }
        Ok(())
    }

    /// A zone too small for the icon stays plain.
    fn draw_icon(&self, ui: &Ui<'_, '_, TilingAction>, app: &AppId, zone: Rect) -> Result<()> {
        if zone.width < ICON || zone.height < ICON {
            return Ok(());
        }
        let place = Rect::new(
            zone.x + (zone.width - ICON) / 2.0,
            zone.y + (zone.height - ICON) / 2.0,
            ICON,
            ICON,
        );
        self.icons.draw(ui, app, place)
    }

    fn draw_buttons(&self, ui: &mut Ui<'_, '_, TilingAction>, row: Rect) -> Result<()> {
        let area = Rect::new(row.right() - BUTTON_WIDTH, row.y, BUTTON_WIDTH, row.height);
        match self.overview.sharing {
            Sharing::Active => ui.button(Slot {
                area,
                name: "Put back",
                action: TilingAction::Undo,
            }),
            Sharing::Possible => ui.main_button(Slot {
                area,
                name: "Arrange",
                action: TilingAction::Arrange,
            }),
        }
    }

    /// What the user should know: windows left alone, or none to move.
    fn notes(&self) -> Option<String> {
        if !self.overview.left_alone.is_empty() {
            return Some(self.overview.left_alone.join(". "));
        }
        let is_empty = self.overview.apps.is_empty();
        is_empty.then(|| "Open a window on this screen, then apply a layout".to_owned())
    }
}

impl View for TilingView {
    type Action = TilingAction;

    fn name(&self) -> &'static str {
        "Ledge tiling"
    }

    fn size(&self) -> PanelSize {
        let lines = self.layouts().len().div_ceil(LAYOUTS_PER_ROW);
        let line = self.picture().1 + NAME + ROW_GAP;
        let layouts = std::iter::repeat_n(line, lines).sum::<f32>();
        let notes = self.notes().map_or(0.0, |_| NOTES + ROW_GAP);
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING
                + TITLE
                + ROW_GAP
                + layouts
                + notes
                + 2.0 * SLIDER
                + 3.0 * ROW_GAP
                + KEYS
                + BUTTON,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, TilingAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), ROW_GAP);
        self.draw_header(ui, rows.row(TITLE))?;
        for layouts in self.layouts().chunks(LAYOUTS_PER_ROW) {
            self.draw_layouts(ui, rows.row(self.picture().1 + NAME), layouts)?;
        }
        let gaps = self.preferences.get().tiling_gaps;
        for (name, Gap(gap), action) in [
            ("Between", gaps.inner, TilingAction::Gap),
            ("Around", gaps.outer, TilingAction::OuterGap),
        ] {
            let area = rows.row(SLIDER);
            let slot = Slot { area, name, action };
            ui.slider(slot, small(gap) / small(Gap::MAX.0), &format!("{gap} px"))?;
        }
        if let Some(notes) = self.notes() {
            ui.paragraph(&notes, rows.row(NOTES))?;
        }
        ui.note(
            "Ctrl+Alt with an arrow goes to a window, Shift swaps, F lets one float",
            rows.row(KEYS),
            Align::Left,
        )?;
        self.draw_buttons(ui, rows.row(BUTTON))
    }

    fn act(&mut self, action: TilingAction, gesture: Gesture) -> Response {
        match action {
            TilingAction::Gap => return self.change_gap(|gaps| &mut gaps.inner, gesture),
            TilingAction::OuterGap => return self.change_gap(|gaps| &mut gaps.outer, gesture),
            _ => {}
        }
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        let monitor = self.display().screen.monitor.clone();
        match action {
            TilingAction::Screen(index) => self.show_screen(index),
            TilingAction::Layout(layout) => {
                self.tiling.share(&monitor, Some(layout));
                self.show_screen(self.screen);
            }
            TilingAction::Undo => {
                self.tiling.undo(&monitor);
                self.show_screen(self.screen);
            }
            TilingAction::Arrange => {
                self.tiling.share(&monitor, Some(self.chosen));
                self.show_screen(self.screen);
            }
            TilingAction::Gap | TilingAction::OuterGap => return Response::Ignored,
        }
        Response::Redraw
    }

    fn refresh(&mut self) -> bool {
        let overview = match self.overview.sharing {
            Sharing::Active => self.tiling.overview(self.display()),
            // Reading the windows again at each wake-up would cost too much.
            Sharing::Possible => self.overview.clone(),
        };
        let version = self.icons.version();
        let has_changed = overview != self.overview || version != self.icons_version;
        self.overview = overview;
        self.icons_version = version;
        has_changed
    }
}

/// Settings of a few pixels, exact as a decimal number.
fn small(value: i32) -> f32 {
    to_dip(value, 1.0)
}

/// What tells a screen from the others: its shape, or its place when several have the same one.
fn screen_name(display: &Display, all: &[Display]) -> &'static str {
    let is_portrait = |one: &Display| one.screen.work_area.is_portrait();
    let alike = |one: &&Display| is_portrait(one) == is_portrait(display);
    match (all.iter().filter(alike).count(), display.role) {
        (1, _) if is_portrait(display) => "Portrait",
        (1, _) => "Landscape",
        (_, MonitorRole::Primary) => "Main",
        _ => "Other",
    }
}
