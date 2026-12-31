//! The bar of the primary screen: a row of pills, each in its own window, above its own island of glass.

mod apps;
mod banner;
mod content;
mod desktops;
mod dock;
mod dragging;
mod entry;
mod files;
mod greeting;
mod hover;
mod input;
mod keyboard;
mod layout;
mod leaving;
mod live;
mod meter;
#[cfg(test)]
mod pictures;
mod pill;
mod places;
mod preview;
mod reorder;
mod retreat;
mod slide;
mod status;
mod tools;
mod tooltip;
mod traffic;
mod tray;

use std::time::{Duration, Instant};

use jiff::civil::DateTime;
use ledge_core::{
    settings::{BarModules, Module},
    spring::Motion,
    switch::Switch,
};
use ledge_win::{
    Result,
    appbar::{Edge, Reservation},
    fullscreen::{self, FullScreenWatcher},
    monitors::Monitor,
    shell::Waker,
    surface::{Compositor, Surface},
};

use crate::{
    desktop::{AppKey, Desktop},
    features::{Features, PanelKind, caption},
    panel::PanelStack,
    ui::{Theme, to_dip},
};
use apps::AppsPill;
use banner::Banner;
use content::Content;
pub use desktops::{DesktopAction, DesktopDot, DesktopsPill};
use dock::Dock;
use dragging::Drag;
use files::Files;
pub use greeting::greeting_at;
use hover::Hover;
pub use input::BarRequest;
use keyboard::Keyboard;
use layout::{BAR_HEIGHT, EDGE_GAP, beside, row, width_of_row};
pub use layout::{RADIUS as PILL_RADIUS, to_pixels};
use leaving::brink_of;
pub use live::{LivePill, Percent, Picture};
pub use meter::{Form, HISTORY, Meter, color_of, draw_curve, draw_history};
use pill::Pill;
pub use pill::PillKind;
use preview::{Card, Preview, Shown, fitting, size_of};
pub use reorder::position_of;
use retreat::Retreat;
pub use status::{PanelSign, Status, StatusAction};
pub use tools::ToolSign;
use tools::ToolsPill;
use tooltip::{Hint, Tooltip};
pub use traffic::TrafficPill;
use tray::TrayPill;

/// Long enough to cross the bar without opening anything.
const PREVIEW_DELAY: Duration = Duration::from_millis(140);

/// What leaves first when the bar is full.
const LEAST: [PillKind; 6] = [
    PillKind::Greeting,
    PillKind::Network,
    PillKind::Disk,
    PillKind::Graphics,
    PillKind::Processor,
    PillKind::Memory,
];

/// What the bar shows, and how.
pub struct Scene<'a> {
    pub desktop: &'a Desktop,
    pub features: &'a Features,
    pub panels: &'a PanelStack,
    pub modules: &'a BarModules,
    pub now: DateTime,
    pub theme: Theme,
    pub motion: Motion,
    /// Whether the bar hides when it is not used.
    pub hides: Switch,
}

pub struct Bar {
    monitor: Monitor,
    edge: Edge,
    /// Under the pills, so it is made first.
    dock: Dock,
    pills: Vec<Pill>,
    banner: Banner,
    preview: Preview,
    /// The app whose windows are shown.
    hover: Hover<AppKey>,
    /// The control whose name is shown.
    hint: Hover<Hint>,
    tooltip: Tooltip,
    files: Files,
    drag: Option<Drag>,
    keyboard: Option<Keyboard>,
    has_panel: bool,
    /// `None` before the first drawing.
    theme: Option<Theme>,
    is_tray_open: bool,
    /// A full-screen app has the screen: nothing of the bar is visible.
    is_aside: bool,
    /// Wakes Ledge when an app enters or leaves full screen.
    full_screen: FullScreenWatcher,
    /// `None` while the bar hides by itself: windows then use the whole screen.
    reservation: Option<Reservation>,
    retreat: Retreat,
    /// A thin window along the edge, which calls the bar back.
    brink: Surface,
}

impl Bar {
    pub fn open(
        compositor: &Compositor,
        monitor: Monitor,
        edge: Edge,
        waker: Waker,
    ) -> Result<Self> {
        let dock = Dock::open(compositor, &monitor, edge)?;
        let pills = PillKind::ALL
            .into_iter()
            .map(|kind| Pill::open(compositor, kind, &monitor))
            .collect::<Result<Vec<_>>>()?;
        let apps = pills.iter().find(|pill| pill.kind == PillKind::Apps);
        let files = Files::accept(apps, waker);
        let full_screen = fullscreen::watch(monitor.clone(), move || waker.wake())?;
        let brink = compositor.surface("Ledge edge", brink_of(&monitor, edge), monitor.scale)?;
        Ok(Self {
            banner: Banner::open(compositor, &monitor)?,
            preview: Preview::open(compositor, &monitor)?,
            tooltip: Tooltip::open(compositor, &monitor)?,
            monitor,
            edge,
            dock,
            pills,
            hover: Hover::after(PREVIEW_DELAY),
            hint: Hover::after(PREVIEW_DELAY),
            files,
            drag: None,
            keyboard: None,
            has_panel: false,
            theme: None,
            is_tray_open: false,
            is_aside: false,
            full_screen,
            reservation: None,
            retreat: Retreat::new(Instant::now()),
            brink,
        })
    }

    pub const fn scale(&self) -> f32 {
        self.monitor.scale
    }

    /// Goes to the other side of the screen. Returns false when the bar is already there.
    ///
    /// # Errors
    /// Fails when Windows refuses the new place.
    pub fn follow_edge(&mut self, edge: Edge) -> Result<bool> {
        if self.edge == edge {
            return Ok(false);
        }
        let brink = brink_of(&self.monitor, edge);
        self.brink.place(brink, self.monitor.scale)?;
        self.dock.follow_edge(&self.monitor, edge)?;
        self.call_back();
        self.edge = edge;
        self.reserve_space();
        Ok(true)
    }

    /// Leaves the screen to a full-screen app, and comes back after it. Returns true while the bar is
    /// away.
    pub fn step_aside(&mut self, switch: Switch) -> bool {
        let is_aside = switch.is_on() && self.full_screen.is_covered();
        if self.is_aside != is_aside {
            self.is_aside = is_aside;
            self.show_pills(Instant::now());
            if is_aside {
                self.banner.hide();
                self.preview.hide();
                self.hover.dismiss();
                self.hint.dismiss();
                self.cancel_drag();
            }
        }
        is_aside
    }

    /// Whether a full-screen app has the screen.
    pub const fn is_covered(&self) -> bool {
        self.is_aside
    }

    /// Lays the pills out again and redraws those whose content changed.
    pub fn refresh(&mut self, scene: &Scene<'_>) -> Result<()> {
        if !self.is_dragging() {
            let order = scene.modules.as_slice();
            self.pills
                .sort_by_key(|pill| rank(order.iter().position(|one| *one == pill.kind.module())));
        }
        let now = Instant::now();
        self.follow_use(scene, now)?;
        let mut widths = Vec::with_capacity(self.pills.len());
        for pill in &mut self.pills {
            let content = content_of(pill.kind, scene, self.is_tray_open);
            widths.extend(pill.update(content, scene.theme)?);
        }
        self.make_room(&mut widths);
        let places = row(&widths, &self.joined(), &self.monitor, self.edge);
        if !self.retreat.is_gone(now) {
            let shown = self.pills.iter_mut().filter(|pill| pill.has_content());
            for (pill, place) in shown.zip(places) {
                pill.show_at(place, self.monitor.scale, (scene.motion, now))?;
            }
        }
        self.theme = Some(scene.theme);
        self.carry_pills()?;
        self.refresh_banner(scene.features, scene.theme)?;
        self.refresh_preview(scene, now)
    }

    /// Keeps the islands under the pills, while they slide too.
    fn carry_pills(&mut self) -> Result<()> {
        let Some(theme) = self.theme else {
            return Ok(());
        };
        // A pill that became a panel has its island there.
        let shown = self
            .pills
            .iter()
            .filter(|pill| pill.has_content() && !pill.is_grown());
        let places = shown.map(|pill| pill.surface().bounds());
        self.dock.carry(places, theme)
    }

    /// The pills that show, from left to right, with those that share an island together.
    fn islands(&self) -> Vec<Vec<PillKind>> {
        let mut islands: Vec<Vec<PillKind>> = Vec::new();
        let shown = self.pills.iter().filter(|pill| pill.has_content());
        for (pill, is_joined) in shown.zip(self.joined()) {
            match islands.last_mut() {
                Some(island) if is_joined => island.push(pill.kind),
                _ => islands.push(vec![pill.kind]),
            }
        }
        islands
    }

    /// For each pill that shows, whether it shares the island of the one before. They part while
    /// the user moves one.
    fn joined(&self) -> Vec<bool> {
        let shown = self.pills.iter().filter(|pill| pill.has_content());
        let mut before = None;
        shown
            .map(|pill| {
                let earlier = before.replace(pill.kind);
                !self.is_dragging() && earlier.is_some_and(|earlier| pill.kind.joins(earlier))
            })
            .collect()
    }

    /// Hides what matters least while the row is wider than the screen.
    fn make_room(&mut self, widths: &mut Vec<f32>) {
        let screen = to_dip(self.monitor.bounds.width.cast_signed(), self.monitor.scale);
        for kind in LEAST {
            if width_of_row(widths) <= screen {
                return;
            }
            let mut shown = self.pills.iter_mut().filter(|pill| pill.has_content());
            if let Some(index) = shown.position(|pill| pill.kind == kind) {
                widths.remove(index);
            }
            if let Some(pill) = self.pills.iter_mut().find(|pill| pill.kind == kind) {
                pill.hide();
            }
        }
    }

    /// Moves what slides. Returns true while another frame is needed.
    pub fn animate(&mut self) -> Result<bool> {
        let now = Instant::now();
        let mut is_moving = false;
        for pill in &mut self.pills {
            is_moving |= pill.animate(now)?;
        }
        is_moving |= self.slide(now)?;
        self.carry_pills()?;
        Ok(self.tooltip.animate(now)? || is_moving)
    }

    fn refresh_banner(&mut self, features: &Features, theme: Theme) -> Result<()> {
        let Some(clock) = self.visible_pill(PillKind::Clock) else {
            return Ok(());
        };
        let anchor = (clock.resting_place(), self.edge);
        self.banner
            .refresh(features.notifications(), anchor, &self.monitor, theme)
    }

    fn refresh_preview(&mut self, scene: &Scene<'_>, now: Instant) -> Result<()> {
        if self.has_panel || self.is_dragging() {
            self.hover.dismiss();
            self.hint.dismiss();
        }
        self.hover.update(now);
        self.hint.update(now);
        for due in [self.hover.due(), self.hint.due(), self.files.due()]
            .into_iter()
            .flatten()
        {
            scene.features.alarm.ring_at(due);
        }
        let wanted = self.windows_to_show(scene);
        // The windows of an app already carry their names.
        let hint = self.hint.shown().filter(|_| wanted.is_none()).cloned();
        let place = (&self.monitor, self.edge);
        self.tooltip
            .refresh(hint, place, (scene.theme, scene.motion))?;
        self.preview.refresh(wanted, self.monitor.scale)
    }

    /// The windows of the app under the pointer. An app that is closed has nothing to show.
    fn windows_to_show(&self, scene: &Scene<'_>) -> Option<Shown> {
        let key = self.hover.shown()?;
        let app = scene.desktop.apps().iter().find(|app| app.key == *key)?;
        let icon = self.icon_of(key)?;
        let monitor = &self.monitor;
        let width = to_dip(monitor.bounds.width.cast_signed(), monitor.scale);
        let cards: Vec<Card> = scene
            .desktop
            .windows_of(app)
            .take(fitting(app.windows.len(), width))
            .map(|window| Card {
                window: window.id,
                title: caption(window),
            })
            .collect();
        (!cards.is_empty()).then(|| Shown {
            bounds: beside(icon, size_of(cards.len()), self.edge, monitor),
            cards,
            theme: scene.theme,
        })
    }

    /// Joins the pills to their panels, and separates the others.
    pub fn join(&mut self, panels: &PanelStack) -> Result<()> {
        self.has_panel = panels.has_open();
        let islands = self.islands();
        for pill in &mut self.pills {
            pill.set_panel(panels.is_attached_to(pill.kind));
            let island = islands.iter().find(|kinds| kinds.contains(&pill.kind));
            // The whole island turns into the panel of one of its pills.
            let mut growths = island.into_iter().flatten();
            pill.grow(growths.find_map(|&kind| panels.growth_of(kind)))?;
        }
        Ok(())
    }

    fn reserve_space(&self) {
        if let Some(reservation) = &self.reservation {
            let thickness = to_pixels(BAR_HEIGHT + 2.0 * EDGE_GAP, self.monitor.scale);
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

/// A pill that is switched off goes after the others.
fn rank(position: Option<usize>) -> usize {
    position.unwrap_or(usize::MAX)
}

/// What a pill shows now, or `None` when it is switched off or has nothing to show.
fn content_of(kind: PillKind, scene: &Scene<'_>, is_tray_open: bool) -> Option<Content> {
    if !scene.modules.switch(kind.module()).is_on() {
        return None;
    }
    let (features, panels) = (scene.features, scene.panels);
    match kind {
        // The panel already says it, unless it is the one that grew from this pill.
        PillKind::Timer if panels.is_open(PanelKind::Timer) && !panels.is_attached_to(kind) => None,
        PillKind::Apps => Some(Content::Apps(AppsPill {
            launcher: features.launcher(),
            apps: scene.desktop.apps().to_vec(),
            readout: features.apps.readout(),
        })),
        PillKind::Tools => {
            let tools = features.tools();
            (!tools.is_empty()).then_some(Content::Tools(ToolsPill { tools }))
        }
        PillKind::Memory | PillKind::Processor | PillKind::Graphics | PillKind::Disk => {
            features.meter(kind).map(Content::Meter)
        }
        PillKind::Network => Some(Content::Traffic(features.traffic())),
        PillKind::ShowDesktop => Some(Content::ShowDesktop),
        PillKind::Greeting => greeting(scene).map(|pill| news_or(features, pill)),
        PillKind::Music => features.live(kind).map(|pill| news_or(features, pill)),
        PillKind::Tray => {
            let (items, pinning) = features.tray_items();
            (!items.is_empty()).then_some(Content::Tray(TrayPill {
                items,
                pinning,
                is_open: is_tray_open,
            }))
        }
        PillKind::Desktops => features.desktops.pill().map(Content::Desktops),
        PillKind::Status => Some(Content::Status(features.status())),
        PillKind::Clock => Some(Content::clock(scene.now, features.clock_panel())),
        PillKind::LoginCode => features.live(kind).map(Content::Code),
        kind => features.live(kind).map(Content::Live),
    }
}

/// The music takes the place of the greeting.
fn greeting(scene: &Scene<'_>) -> Option<LivePill> {
    let has_music = scene.modules.switch(Module::Music).is_on()
        && scene.features.live(PillKind::Music).is_some();
    (!has_music).then(|| greeting::pill(scene.now.time()))
}

/// A new volume shows for a moment in the middle of the bar.
fn news_or(features: &Features, pill: LivePill) -> Content {
    Content::Live(features.new_volume(pill.width).unwrap_or(pill))
}
