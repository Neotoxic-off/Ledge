//! The look of the bar and of the panels: the styles of the gallery and the picture of the user.

mod draw;
mod view;
mod worker;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use ledge_core::{settings::Opacity, style::GalleryStyle};
use ledge_win::shell::Waker;

use crate::{panel::Backdrop, preferences::Preferences, worker::Worker};
pub use view::LookView;
use worker::{Request, Update};

pub struct Looks {
    preferences: Rc<Preferences>,
    worker: Worker<Request, Update>,
    gallery: RefCell<Gallery>,
    /// The picture of the settings, as last applied.
    followed: RefCell<Option<PathBuf>>,
    backdrop: RefCell<Option<Rc<Backdrop>>>,
    revision: Cell<u64>,
}

#[derive(Clone, Default)]
enum Gallery {
    /// Not opened yet: nothing was asked.
    #[default]
    Closed,
    Loading,
    Ready(Rc<[GalleryStyle]>),
    Unreachable,
}

impl Looks {
    pub fn start(waker: Waker, preferences: &Rc<Preferences>) -> Self {
        Self {
            preferences: Rc::clone(preferences),
            worker: Worker::start("looks", waker, worker::run),
            gallery: RefCell::default(),
            followed: RefCell::default(),
            backdrop: RefCell::default(),
            revision: Cell::new(0),
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            self.revision.set(self.revision.get() + 1);
            match update {
                Update::Gallery(Some(styles)) => {
                    self.gallery.replace(Gallery::Ready(styles.into()));
                }
                Update::Gallery(None) => {
                    self.gallery.replace(Gallery::Unreachable);
                }
                Update::Chosen(path) => self.use_picture(path),
                // The user may have chosen another one meanwhile.
                Update::Picture(path, picture)
                    if self.followed.borrow().as_ref() == Some(&path) =>
                {
                    let backdrop = picture.map(|picture| Rc::new(Backdrop::new(picture)));
                    self.backdrop.replace(backdrop);
                }
                Update::Picture(..) => {}
            }
        }
    }

    /// Applies the picture of the settings, when it changed.
    pub fn follow(&self) {
        let wanted = self.preferences.get().look.picture.clone();
        if *self.followed.borrow() == wanted {
            return;
        }
        self.followed.replace(wanted.clone());
        self.backdrop.replace(None);
        if let Some(path) = wanted {
            self.worker.request(Request::Read(path));
        }
    }

    pub fn backdrop(&self) -> Option<Rc<Backdrop>> {
        self.backdrop.borrow().clone()
    }

    /// The gallery is asked for only when the user opens it.
    fn open_gallery(&self) {
        let is_known = matches!(*self.gallery.borrow(), Gallery::Loading | Gallery::Ready(_));
        if !is_known {
            self.gallery.replace(Gallery::Loading);
            self.worker.request(Request::Gallery);
        }
    }

    fn gallery(&self) -> Gallery {
        self.gallery.borrow().clone()
    }

    fn choose_picture(&self) {
        self.worker.request(Request::Choose);
    }

    /// Behind opaque panels the picture would not be seen.
    fn use_picture(&self, path: PathBuf) {
        self.preferences.change(|settings| {
            settings.look.picture = Some(path);
            settings.look.panel_opacity = Opacity::MIN;
        });
    }
}
