//! The application: owns the state, reacts to events and draws.

mod bar_place;
mod requests;
mod windowing;

use std::{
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
    shell::{Application, Event, Waker},
    surface::{Compositor, Input, SurfaceId},
};

use windowing::pill_of;

use crate::{
    JOURNAL_FILE,
    bar::{Bar, PillKind, Scene},
    desktop::Desktop,
    features::{DropZone, Features, PanelKind, Request, Switcher},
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
    switcher: Switcher,
    shortcuts: Shortcuts,
    desktop: Desktop,
    features: Features,
    preferences: Rc<Preferences>,
    compositor: Compositor,
    painter: Rc<Painter>,
    waker: Waker,
    guardian: Guardian,
    journal: PathBuf,
}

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
            switcher: features.switcher(waker),
            shortcuts: Shortcuts::new(waker),
            desktop: Desktop::watch(waker).context("cannot follow the open windows")?,
            features,
            preferences,
            compositor,
            painter,
            waker,
            guardian: Guardian::start()?,
            journal: folder.join(JOURNAL_FILE),
        };
        app.open_bar()?;
        app.refresh()?;
        Ok(app)
    }

    fn react(&mut self, event: Event) -> anyhow::Result<()> {
        match event {
            Event::Heartbeat => {
                self.guardian.beat(&self.journal)?;
                self.shortcuts.keep_alive();
                // A release of Alt that already arrived comes first.
                self.run_commands();
                self.switcher.keep_alive();
                self.features.tiling.forget_closed();
                self.features.tick(ZonedDateTime::now().datetime());
                self.panels.refresh();
                if self.bar.is_none() {
                    // Nothing else opens it again: its windows hear about the screens.
                    self.open_bar()?;
                }
            }
            Event::Input(_, Input::DisplayChanged) | Event::TaskbarHidden => {
                self.panels.clear();
                self.features.context_menu.close();
                self.open_bar()?;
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
        self.serve_features()?;
        self.refresh()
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
                Request::Open(_) | Request::Show(_) => {}
            }
        }
        Ok(())
    }

    fn react_to_input(&mut self, surface: SurfaceId, input: Input) -> anyhow::Result<()> {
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
        let origin = self.bar.as_ref().and_then(|bar| bar.origin(pill));
        let (Some(origin), Some(view)) = (origin, self.features.view(kind)) else {
            return Ok(());
        };
        let appearance = self.appearance(kind)?;
        let origin = on_screen(self.screen.as_ref(), origin);
        Ok(self
            .panels
            .open(&self.compositor, &origin, (kind, view), appearance)?)
    }

    fn appearance(&self, kind: PanelKind) -> ledge_win::Result<Appearance> {
        let look = &self.preferences.get().look;
        Ok(Appearance::new(look, kind, ease_of_access::read()?))
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let ease = ease_of_access::read()?;
        self.follow_text_size(ease.text_scale)?;
        self.follow_shortcuts();
        let settings = self.preferences.get();
        if let Some(bar) = &mut self.bar {
            if bar.follow_edge(edge_of(settings.edge)) {
                // They grew from the other side of the screen.
                self.panels.clear();
            }
            self.features.follow_settings(&self.painter, bar.scale())?;
        }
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
            bar.join(&self.panels);
            bar.refresh(&Scene {
                desktop: &self.desktop,
                features: &self.features,
                panels: &self.panels,
                modules: &settings.modules,
                now: ZonedDateTime::now().datetime(),
                theme: bar_theme(look, ease),
                motion: allowed_motion(look.motion, ease),
            })?;
            self.features.window_motion.set_icons(|| bar.window_icons());
        }
        Ok(self.compositor.commit()?)
    }

    /// Returns true while a panel or a pill moves.
    fn animate_panels(&mut self) -> anyhow::Result<bool> {
        let has_features_moving =
            self.features
                .animate(&self.compositor, &self.painter, ease_of_access::read()?);
        let is_bar_moving = match &mut self.bar {
            Some(bar) => bar.animate()?,
            None => false,
        };
        if self.panels.animate()? > 0 {
            self.refresh()?;
            self.painter.trim();
        } else {
            self.compositor.commit()?;
        }
        Ok(self.panels.is_moving() || has_features_moving || is_bar_moving)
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
