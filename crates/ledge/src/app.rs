//! The application: owns the state, reacts to events and draws.

mod bar_place;
mod requests;
mod windowing;

use std::{
    mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use anyhow::Context;
use jiff::ZonedDateTime;
use ledge_core::settings::{self, Feature, Look};
use ledge_win::{
    appbar,
    canvas::Painter,
    ease_of_access::{self, EaseOfAccess, TextScale},
    monitors::Monitor,
    shell::{self, Application, Event, Waker},
    surface::{Compositor, Input, SurfaceId},
};

use windowing::pill_of;

use crate::{
    JOURNAL_FILE,
    bar::{Bar, PillKind, Scene},
    commands::Commands,
    desktop::Desktop,
    features::{DropZone, Features, PanelKind, Request, Switcher, TabStrips, go_to},
    guardian::Guardian,
    panel::{Appearance, Origin, PanelStack, allowed_motion},
    preferences::Preferences,
    shortcuts::Shortcuts,
    ui::Theme,
};

const SETTINGS_FILE: &str = "settings.json";

pub struct App {
    // Declared first: surfaces close before the devices that draw them.
    panels: PanelStack,
    /// Absent while Windows reports no screen, for example when they are all unplugged.
    bar: Option<Bar>,
    /// The screen of the bar, with the scale that Windows gives it.
    screen: Option<Monitor>,
    /// The size of the texts when the bar was opened.
    bar_text: TextScale,
    drop_zone: DropZone,
    tab_strips: TabStrips,
    switcher: Switcher,
    shortcuts: Shortcuts,
    commands: Commands,
    desktop: Desktop,
    features: Features,
    preferences: Rc<Preferences>,
    compositor: Compositor,
    painter: Rc<Painter>,
    waker: Waker,
    guardian: Guardian,
    journal: PathBuf,
    /// Read again at each beat: a frame must not wait for the registry.
    ease: EaseOfAccess,
    /// Something happened since the last refresh.
    needs_refresh: bool,
    /// The screens changed: every window of Ledge hears it, but the bar opens again only once.
    needs_bar: bool,
    /// The pill whose menu opened last.
    menu_pill: Option<PillKind>,
    /// How many refreshes failed one after the other.
    failures: u32,
}

/// About half a minute of heartbeats: Explorer may need a while to start again.
const MOST_FAILURES: u32 = 15;

impl App {
    pub fn start(folder: &Path, waker: Waker) -> anyhow::Result<Self> {
        let painter = Rc::new(Painter::new().context("cannot start the drawing devices")?);
        let compositor = Compositor::new(Rc::clone(&painter))?;
        let preferences = Rc::new(Preferences::load(folder.join(SETTINGS_FILE), waker));
        let features = Features::start(folder, waker, Rc::clone(&preferences))
            .context("cannot start a feature")?;
        let mut app = Self {
            panels: PanelStack::default(),
            bar: None,
            screen: None,
            bar_text: TextScale::USUAL,
            drop_zone: DropZone::default(),
            tab_strips: TabStrips::default(),
            switcher: features.switcher(waker),
            shortcuts: Shortcuts::new(waker),
            commands: Commands::listen(waker),
            desktop: Desktop::watch(waker).context("cannot follow the open windows")?,
            features,
            preferences,
            compositor,
            painter,
            waker,
            guardian: Guardian::start()?,
            journal: folder.join(JOURNAL_FILE),
            ease: ease_of_access::read()?,
            needs_refresh: false,
            needs_bar: false,
            menu_pill: None,
            failures: 0,
        };
        app.open_bar()?;
        app.refresh()?;
        Ok(app)
    }

    fn react(&mut self, event: Event) -> anyhow::Result<()> {
        // Once for all the events of a frame, even when this one fails.
        self.needs_refresh = true;
        match event {
            Event::Heartbeat => {
                self.guardian.beat(&self.journal)?;
                self.ease = ease_of_access::read()?;
                self.shortcuts.keep_alive();
                // A release of Alt that already arrived comes first.
                self.run_commands();
                self.switcher.keep_alive();
                self.features.windows.tiling.reconcile();
                self.features.tick(ZonedDateTime::now().datetime());
                self.panels.refresh();
                // A new scale is not always announced, and nothing else opens a missing bar.
                self.needs_bar |= self.bar.is_none() || self.has_moved_screen()?;
            }
            Event::Input(_, Input::DisplayChanged) | Event::TaskbarHidden => {
                self.features.windows.tiling.reconcile();
                self.needs_bar = true;
            }
            Event::Input(surface, input) => self.react_to_input(surface, input)?,
            Event::Woken => {
                self.features.poll();
                self.panels.refresh();
                self.run_commands();
                let request = self.bar.as_mut().and_then(Bar::follow_files);
                request.map_or(Ok(()), |request| self.answer(request))?;
                self.switcher.poll(&self.compositor)?;
            }
        }
        self.serve_features()
    }

    /// Does what the features asked for.
    fn serve_features(&mut self) -> anyhow::Result<()> {
        for request in self.features.requests() {
            match request {
                Request::Open(panel) if !self.panels.is_open(panel) => {
                    self.toggle_panel(panel, pill_of(panel))?;
                }
                // A game or a film is never covered; the sound is enough.
                Request::Show(panel)
                    if !self.panels.is_open(panel)
                        && !self.bar.as_ref().is_some_and(Bar::is_covered) =>
                {
                    self.show_panel(panel, pill_of(panel))?;
                }
                Request::UseDesktops(action) => self
                    .features
                    .desktops
                    .run(action)
                    .context("cannot use the desktops")?,
                Request::Open(_) | Request::Show(_) => {}
            }
        }
        Ok(())
    }

    fn react_to_input(&mut self, surface: SurfaceId, input: Input) -> anyhow::Result<()> {
        if self.tab_strips.owns(surface) {
            if let Some(window) = self.tab_strips.handle(surface, input) {
                go_to(window);
            }
            return Ok(());
        }
        if self.switcher.handle(surface, input)?
            || self.panels.handle(surface, input)
            || self.features.context_menu.handle(surface, input)
        {
            return Ok(());
        }
        let request = self.bar.as_mut().and_then(|bar| bar.handle(surface, input));
        request.map_or(Ok(()), |request| self.answer(request))
    }

    /// Opens a panel for the user, who goes on with the keyboard in it, or closes it.
    fn toggle_panel(&mut self, kind: PanelKind, pill: PillKind) -> anyhow::Result<()> {
        self.show_panel(kind, pill)?;
        if self.panels.is_open(kind) {
            // Windows may refuse the keyboard; the mouse still works.
            let _has_focus = self.panels.focus(kind);
        }
        Ok(())
    }

    fn show_panel(&mut self, kind: PanelKind, pill: PillKind) -> anyhow::Result<()> {
        if self.panels.toggle(kind) {
            return Ok(());
        }
        let origin = self.bar.as_ref().and_then(|bar| bar.origin(kind, pill));
        let (Some(origin), Some(view)) = (origin, self.features.view(kind)) else {
            return Ok(());
        };
        let appearance = self.appearance(kind);
        let origin = on_screen(self.screen.as_ref(), origin);
        Ok(self
            .panels
            .open(&self.compositor, &origin, (kind, view), appearance)?)
    }

    fn appearance(&self, kind: PanelKind) -> Appearance {
        Appearance::new(&self.preferences.get().look, kind, self.ease)
    }

    /// Does once what the events of a frame made necessary.
    fn catch_up(&mut self) -> anyhow::Result<()> {
        if mem::take(&mut self.needs_bar) {
            self.panels.clear();
            self.features.context_menu.close();
            self.open_bar()?;
        }
        if self.needs_refresh {
            self.refresh()?;
        }
        Ok(())
    }

    /// Without a drawing device there would be no bar and no taskbar: the guardian gives the taskbar back.
    fn count_failure(&mut self, error: &anyhow::Error) {
        eprintln!("ledge: {error:#}");
        self.failures += 1;
        if self.failures == MOST_FAILURES
            && let Err(refused) = shell::request_close()
        {
            eprintln!("ledge: cannot stop: {refused}");
        }
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        self.needs_refresh = false;
        let ease = self.ease;
        self.follow_text_size(ease.text_scale)?;
        self.follow_shortcuts();
        let settings = self.preferences.get();
        if let Some(bar) = &mut self.bar {
            if bar.follow_edge(edge_of(settings.edge))? {
                // They grew from the other side of the screen.
                self.panels.clear();
            }
            self.features
                .follow_settings(&self.painter, bar.scale(), ease)?;
        }
        let has_menu = self.panels.has_open() || self.features.context_menu.is_open();
        self.features.windows.hold_focus(has_menu);
        let switch = settings.feature(Feature::FullScreen);
        if self.bar.as_mut().is_some_and(|bar| bar.step_aside(switch)) {
            self.panels.clear();
            return Ok(self.compositor.commit()?);
        }
        self.desktop
            .refresh(&self.painter, self.features.known_apps())?;
        let look = &settings.look;
        self.panels.restyle(look, ease);
        self.panels.set_backdrop(self.features.looks.backdrop());
        if let Some(bar) = &mut self.bar {
            bar.join(&self.panels)?;
            bar.refresh(&Scene {
                desktop: &self.desktop,
                features: &self.features,
                panels: &self.panels,
                modules: &settings.modules,
                now: ZonedDateTime::now().datetime(),
                theme: bar_theme(look, ease),
                motion: allowed_motion(look.motion, ease),
                hides: settings.feature(Feature::AutoHide),
            })?;
            self.features.window_motion.set_icons(|| bar.window_icons());
        }
        Ok(self.compositor.commit()?)
    }

    /// Returns true while a panel or a pill moves.
    fn animate_panels(&mut self) -> anyhow::Result<bool> {
        let has_features_moving = self
            .features
            .animate(&self.compositor, &self.painter, self.ease);
        let is_switcher_moving = self.switcher.animate()?;
        let is_bar_moving = match &mut self.bar {
            Some(bar) => {
                bar.join(&self.panels)?;
                bar.animate()?
            }
            None => false,
        };
        if self.panels.animate()? > 0 {
            self.refresh()?;
            self.painter.trim();
        } else {
            self.compositor.commit()?;
        }
        Ok(self.panels.is_moving() || has_features_moving || is_switcher_moving || is_bar_moving)
    }
}

impl Application for App {
    fn handle(&mut self, event: Event) {
        if let Err(error) = self.react(event) {
            eprintln!("ledge: {error:#}");
        }
    }

    fn animate(&mut self) -> bool {
        let is_dragging = self.follow_drag();
        match self.catch_up() {
            Ok(()) => self.failures = 0,
            Err(error) => self.count_failure(&error),
        }
        let is_moving = self.animate_panels().unwrap_or_else(|error| {
            eprintln!("ledge: cannot animate the panels: {error:#}");
            self.panels.clear();
            false
        });
        is_moving || is_dragging
    }
}

/// What the user asked of Windows wins over the look.
fn bar_theme(look: &Look, ease: EaseOfAccess) -> Theme {
    Theme::new(look, None).with_contrast(ease.contrast)
}

const fn edge_of(edge: settings::Edge) -> appbar::Edge {
    match edge {
        settings::Edge::Top => appbar::Edge::Top,
        settings::Edge::Bottom => appbar::Edge::Bottom,
    }
}

/// A panel has more room than the bar: it chooses its own size of text.
fn on_screen<'a>(screen: Option<&'a Monitor>, origin: Origin<'a>) -> Origin<'a> {
    match screen {
        Some(monitor) => Origin { monitor, ..origin },
        None => origin,
    }
}
