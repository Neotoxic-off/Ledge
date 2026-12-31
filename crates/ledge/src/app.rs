//! The application: owns the state, reacts to events and draws.

use std::{path::PathBuf, rc::Rc};

use anyhow::Context;
use jiff::ZonedDateTime;
use ledge_win::{
    appbar::Edge,
    canvas::{Color, Painter},
    monitors,
    shell::{Application, Event},
    surface::{Compositor, Input},
};

use crate::{bar::Bar, guardian::Guardian, ui::Theme};

/// Provisional look, until the settings provide one.
const THEME: Theme = Theme {
    background: Color::new(0.047, 0.051, 0.059, 1.0),
    border: Color::new(1.0, 1.0, 1.0, 0.10),
    text: Color::new(0.96, 0.96, 0.97, 1.0),
    muted: Color::new(0.725, 0.745, 0.773, 1.0),
};

pub struct App {
    compositor: Compositor,
    bars: Vec<Bar>,
    guardian: Guardian,
    journal: PathBuf,
}

impl App {
    pub fn start(journal: PathBuf) -> anyhow::Result<Self> {
        let painter = Painter::new().context("cannot start the drawing devices")?;
        let compositor = Compositor::new(Rc::new(painter))?;
        let mut app = Self {
            bars: open_bars(&compositor)?,
            compositor,
            guardian: Guardian::start()?,
            journal,
        };
        app.refresh()?;
        Ok(app)
    }

    fn react(&mut self, event: Event) -> anyhow::Result<()> {
        match event {
            Event::Heartbeat => self.guardian.beat(&self.journal)?,
            Event::Input(_, Input::DisplayChanged) | Event::TaskbarHidden => {
                self.bars.clear();
                self.bars = open_bars(&self.compositor)?;
            }
            Event::Input(surface, input) => {
                self.bars.iter_mut().any(|bar| bar.handle(surface, input));
            }
            Event::Woken => {}
        }
        self.refresh()
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let now = ZonedDateTime::now().datetime();
        for bar in &mut self.bars {
            bar.refresh(now, THEME)?;
        }
        Ok(self.compositor.commit()?)
    }
}

impl Application for App {
    fn handle(&mut self, event: Event) {
        if let Err(error) = self.react(event) {
            eprintln!("ledge: {error:#}");
        }
    }

    fn animate(&mut self) -> bool {
        false
    }
}

fn open_bars(compositor: &Compositor) -> anyhow::Result<Vec<Bar>> {
    let monitors = monitors::list().context("cannot list the screens")?;
    let bars = monitors
        .into_iter()
        .map(|monitor| Bar::open(compositor, monitor, Edge::Bottom))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(bars)
}
