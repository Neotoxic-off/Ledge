//! The icons that programs put next to the clock, ready to draw.

use std::{
    cell::{Ref, RefCell},
    rc::Rc,
};

use ledge_core::{
    identity::TrayIconId,
    switch::Switch,
    text::{CharLimit, sanitize},
};
use ledge_win::{
    Result,
    apps::Icon,
    canvas::{Image, Painter},
    shell::Waker,
    tray::{TrayButton, TrayHost, TrayIcon, TrayKey, TrayPresence},
};

use super::app_signs::{AppSigns, SignBoard};

const NAME_LIMIT: CharLimit = CharLimit(120);
const UNKNOWN: &str = "Tray icon";

#[derive(Clone)]
pub struct TrayItem {
    pub key: TrayKey,
    /// What the settings remember.
    pub id: TrayIconId,
    pub name: String,
    pub image: Option<Image>,
    /// What `image` was made from.
    pixels: Option<Icon>,
}

#[cfg(test)]
impl TrayItem {
    /// An icon without a picture.
    pub fn plain(key: TrayKey) -> Self {
        Self {
            key,
            id: TrayIconId(key.lasting_name()),
            name: UNKNOWN.to_owned(),
            image: None,
            pixels: None,
        }
    }
}

impl PartialEq for TrayItem {
    fn eq(&self, other: &Self) -> bool {
        // The image follows from the pixels, so it is not compared.
        (self.key, &self.name, &self.pixels) == (other.key, &other.name, &other.pixels)
    }
}

enum Host {
    Off,
    On(TrayHost, TrayPresence),
    /// Not tried again until the user turns the feature off and on.
    Failed,
}

pub struct Tray {
    waker: Waker,
    host: RefCell<Host>,
    items: RefCell<Vec<TrayItem>>,
    signs: RefCell<SignBoard>,
}

impl Tray {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            host: RefCell::new(Host::Off),
            items: RefCell::new(Vec::new()),
            signs: RefCell::default(),
        }
    }

    /// Applies the switch of the settings and takes the latest icons.
    pub fn follow(&self, switch: Switch, painter: &Painter) {
        let mut host = self.host.borrow_mut();
        match (&*host, switch) {
            (Host::Off, Switch::On) => *host = start(self.waker),
            (Host::On(..) | Host::Failed, Switch::Off) => *host = Host::Off,
            _ => {}
        }
        let (icons, signs) = match &mut *host {
            Host::On(tray, presence) => {
                tell_presence(presence, tray.presence());
                (tray.icons(), tray.signs())
            }
            Host::Off | Host::Failed => Default::default(),
        };
        self.signs.borrow_mut().follow(&signs, painter);
        let mut items = self.items.borrow_mut();
        *items = icons
            .into_iter()
            .map(|icon| prepare(icon, &items, painter))
            .collect();
    }

    pub fn items(&self) -> Ref<'_, [TrayItem]> {
        Ref::map(self.items.borrow(), Vec::as_slice)
    }

    /// What programs show on their taskbar button. The same `Rc` while nothing changes.
    pub fn signs(&self) -> Rc<AppSigns> {
        self.signs.borrow().shown()
    }

    pub fn click(&self, key: TrayKey, button: TrayButton) -> Result<()> {
        match &*self.host.borrow() {
            Host::On(tray, _) => tray.click(key, button),
            Host::Off | Host::Failed => Ok(()),
        }
    }
}

fn start(waker: Waker) -> Host {
    match TrayHost::start(move || waker.wake()) {
        Ok(tray) => Host::On(tray, TrayPresence::Listening),
        Err(error) => {
            eprintln!("ledge: cannot receive the tray icons: {error}");
            Host::Failed
        }
    }
}

fn tell_presence(known: &mut TrayPresence, latest: TrayPresence) {
    if *known != latest && latest == TrayPresence::OtherBar {
        eprintln!("ledge: another bar shows the tray icons, Ledge leaves them to it");
    }
    *known = latest;
}

/// Uses the image again when the icon did not change.
fn prepare(icon: TrayIcon, known: &[TrayItem], painter: &Painter) -> TrayItem {
    let name = sanitize(&icon.tip, NAME_LIMIT);
    let former = known.iter().find(|item| item.key == icon.key);
    let same = former.filter(|item| item.pixels == icon.icon);
    let image = match (same, &icon.icon) {
        (Some(item), _) => item.image.clone(),
        (None, Some(pixels)) => painter
            .image(&pixels.pixels, pixels.width, pixels.height)
            .ok(),
        (None, None) => None,
    };
    TrayItem {
        key: icon.key,
        id: former.map_or_else(
            || TrayIconId(icon.key.lasting_name()),
            |item| item.id.clone(),
        ),
        name: if name.is_empty() {
            UNKNOWN.to_owned()
        } else {
            name
        },
        image,
        pixels: icon.icon,
    }
}
