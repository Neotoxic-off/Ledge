//! Icons of apps, loaded away from the interface.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::mpsc::Receiver,
};

use ledge_core::identity::AppId;
use ledge_win::{
    Result,
    apps::{self, Icon, IconSize},
    canvas::{Image, Painter, Rect},
    shell::Waker,
};

use super::catalogue::program_of;
use crate::{
    ui::Ui,
    worker::{Reporter, Wake, Worker, wait},
};

/// Large enough for a 32 dip icon at 150%.
const SIZE: IconSize = IconSize(48);
/// Shown until the icon comes, and for an app without one.
const UNKNOWN_APP: char = '\u{ECAA}';

enum Picture {
    Asked,
    /// Windows has none, or it cannot be used.
    Absent,
    Loaded(Icon),
    Ready(Image),
}

struct Answer {
    app: AppId,
    icon: Option<Icon>,
}

/// Counts the icons received, so that a view knows when to draw again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconsVersion(u32);

pub struct AppIcons {
    worker: Worker<AppId, Answer>,
    pictures: RefCell<HashMap<AppId, Picture>>,
    version: Cell<IconsVersion>,
}

impl AppIcons {
    pub fn start(waker: Waker) -> Self {
        Self {
            worker: Worker::start("app icons", waker, load),
            pictures: RefCell::default(),
            version: Cell::default(),
        }
    }

    pub fn poll(&self) {
        for answer in self.worker.updates() {
            let picture = answer.icon.map_or(Picture::Absent, Picture::Loaded);
            self.pictures.borrow_mut().insert(answer.app, picture);
            self.version
                .set(IconsVersion(self.version.get().0.wrapping_add(1)));
        }
    }

    pub fn version(&self) -> IconsVersion {
        self.version.get()
    }

    /// Draws the icon of an app, or a plain sign while it is not there.
    pub fn draw<A>(&self, ui: &Ui<'_, '_, A>, app: &AppId, area: Rect) -> Result<()> {
        self.draw_faded(ui, app, area, 1.0)
    }

    /// Like [`Self::draw`], for an icon that comes or goes.
    pub fn draw_faded<A>(
        &self,
        ui: &Ui<'_, '_, A>,
        app: &AppId,
        area: Rect,
        opacity: f32,
    ) -> Result<()> {
        match self.ready(app, |icon| ui.canvas.load(icon))? {
            Some(image) => {
                ui.canvas.image(&image, area, opacity);
                Ok(())
            }
            None => ui.icon(UNKNOWN_APP, area),
        }
    }

    /// The icon of an app, or `None` while it is not there.
    pub fn image(&self, painter: &Painter, app: &AppId) -> Result<Option<Image>> {
        self.ready(app, |icon| {
            painter.image(&icon.pixels, icon.width, icon.height)
        })
    }

    /// Whether Windows answered that this app has no icon.
    pub fn is_absent(&self, app: &AppId) -> bool {
        matches!(self.pictures.borrow().get(app), Some(Picture::Absent))
    }

    /// Asks for the icon the first time.
    fn ready(
        &self,
        app: &AppId,
        load: impl FnOnce(&Icon) -> Result<Image>,
    ) -> Result<Option<Image>> {
        let mut pictures = self.pictures.borrow_mut();
        let Some(picture) = pictures.get_mut(app) else {
            pictures.insert(app.clone(), Picture::Asked);
            if !self.worker.send(app.clone()) {
                eprintln!("ledge: the icon thread has stopped");
            }
            return Ok(None);
        };
        if let Picture::Loaded(icon) = picture {
            let loaded = load(icon);
            // A picture that cannot be used is not tried again at each drawing.
            *picture = Picture::Absent;
            *picture = Picture::Ready(loaded?);
        }
        Ok(match picture {
            Picture::Ready(image) => Some(image.clone()),
            _ => None,
        })
    }
}

fn load(requests: &Receiver<AppId>, reporter: &Reporter<Answer>) {
    while let Wake::Request(app) = wait(requests, None) {
        let icon = match program_of(&app) {
            Some(program) => apps::file_icon(program, SIZE),
            None => apps::app_icon(&apps::AppId(app.0.clone()), SIZE),
        };
        let answer = Answer {
            app,
            // An app without an icon keeps the plain sign.
            icon: icon.ok(),
        };
        if !reporter.report(answer) {
            return;
        }
    }
}
