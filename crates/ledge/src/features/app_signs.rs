//! What programs show on their taskbar button, ready to draw.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use ledge_core::text::{CharLimit, sanitize};
use ledge_win::{
    apps::Icon,
    canvas::{Image, Painter},
    tray::{self, AppProgress, AppSign},
    windows_list::WindowId,
};

const MEANING_LIMIT: CharLimit = CharLimit(80);

/// A small icon on the one of an app, such as the count of its messages.
#[derive(Clone)]
pub struct Badge {
    pub image: Image,
    /// Empty when the program does not say it.
    pub meaning: String,
    /// What `image` was made from.
    pixels: Icon,
}

impl PartialEq for Badge {
    fn eq(&self, other: &Self) -> bool {
        // The image follows from the pixels, so it is not compared.
        (&self.meaning, &self.pixels) == (&other.meaning, &other.pixels)
    }
}

pub struct WindowSign {
    pub progress: Option<AppProgress>,
    pub badge: Option<Badge>,
}

pub type AppSigns = HashMap<WindowId, WindowSign>;

/// Prepares the signs again only when a program changed one.
#[derive(Default)]
pub struct SignBoard {
    received: tray::AppSigns,
    shown: Rc<AppSigns>,
}

impl SignBoard {
    pub fn follow(&mut self, received: &tray::AppSigns, painter: &Painter) {
        let is_same = Arc::ptr_eq(&self.received, received)
            || (self.received.is_empty() && received.is_empty());
        if is_same {
            return;
        }
        let shown = received
            .iter()
            .map(|(window, sign)| {
                let known = self
                    .shown
                    .get(window)
                    .and_then(|shown| shown.badge.as_ref());
                let prepared = WindowSign {
                    progress: sign.progress,
                    badge: prepare(sign, known, painter),
                };
                (*window, prepared)
            })
            .collect();
        self.shown = Rc::new(shown);
        self.received = Arc::clone(received);
    }

    pub fn shown(&self) -> Rc<AppSigns> {
        Rc::clone(&self.shown)
    }
}

/// Uses the image again when the icon did not change. `None` also for an icon that cannot be drawn.
fn prepare(sign: &AppSign, known: Option<&Badge>, painter: &Painter) -> Option<Badge> {
    let pixels = sign.badge.as_ref()?;
    let same = known.filter(|badge| badge.pixels == *pixels);
    let image = match same {
        Some(badge) => badge.image.clone(),
        None => painter
            .image(&pixels.pixels, pixels.width, pixels.height)
            .ok()?,
    };
    Some(Badge {
        image,
        meaning: sanitize(&sign.meaning, MEANING_LIMIT),
        pixels: pixels.clone(),
    })
}
