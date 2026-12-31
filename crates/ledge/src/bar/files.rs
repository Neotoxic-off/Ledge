//! Files dragged over the icons of the apps.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_win::{shell::Waker, surface::FileDrag};

use super::{Bar, BarRequest, PillKind, content::PillAction, hover::Hover, pill::Pill};
use crate::{
    desktop::{AppKey, BarApp},
    ui::Point,
};

/// How long files stay over an icon before its window comes forward.
const DELAY: Duration = Duration::from_millis(700);

pub struct Files {
    drags: Rc<RefCell<Vec<FileDrag>>>,
    over: Hover<AppKey>,
}

impl Files {
    /// The bar works without files when Windows refuses them.
    pub fn accept(apps: Option<&Pill>, waker: Waker) -> Self {
        let drags: Rc<RefCell<Vec<FileDrag>>> = Rc::default();
        let queue = Rc::clone(&drags);
        let receive = move |drag| {
            queue.borrow_mut().push(drag);
            waker.wake();
        };
        if let Some(Err(error)) = apps.map(|pill| pill.surface().accept_files(receive)) {
            eprintln!("ledge: no file can be dropped on the bar: {error}");
        }
        Self {
            drags,
            over: Hover::after(DELAY),
        }
    }

    pub const fn due(&self) -> Option<Instant> {
        self.over.due()
    }
}

impl Bar {
    /// Takes what the user did with files since the last call.
    pub fn follow_files(&mut self) -> Option<BarRequest> {
        let now = Instant::now();
        let drags = self.files.drags.take();
        for drag in drags {
            match drag {
                FileDrag::Over { x, y } => {
                    let app = self.point_files(Some((x, y)));
                    self.files.over.point(app.map(|app| app.key), now);
                }
                FileDrag::Left => {
                    self.point_files(None);
                    self.files.over.point(None, now);
                }
                FileDrag::Dropped { x, y, files } => {
                    let app = self.point_files(Some((x, y)));
                    self.point_files(None);
                    self.files.over.point(None, now);
                    return Some(match app {
                        Some(app) => BarRequest::OpenFiles(app, files),
                        None => BarRequest::PinFiles(files),
                    });
                }
            }
        }
        self.files.over.update(now);
        let key = self.files.over.shown().cloned()?;
        self.files.over.dismiss();
        self.app(|app| app.key == key).map(BarRequest::BringForward)
    }

    /// Lights up the icon under the files, and returns its app.
    fn point_files(&mut self, place: Option<(i32, i32)>) -> Option<BarApp> {
        let pill = self
            .pills
            .iter_mut()
            .find(|pill| pill.kind == PillKind::Apps)?;
        let scale = pill.surface().scale();
        pill.set_pointer(place.map(|(x, y)| Point::from_pixels(x, y, scale)));
        match pill.pointed() {
            Some(PillAction::ActivateApp(index)) => self.app_number(index),
            _ => None,
        }
    }
}
