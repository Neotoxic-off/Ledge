//! The applications of the bar: those that are pinned and those that are open.

mod apps;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use ledge_core::identity::AppId;
use ledge_win::{
    Result,
    apps::{IconSize, window_icon},
    canvas::{Image, Painter},
    flash::{self, FlashWatcher},
    shell::Waker,
    windows_list::{self, WindowChange, WindowId, WindowInfo, WindowWatcher},
};

use crate::features::{AppIcons, AppSigns, Catalogue, IconsVersion};
pub use apps::{AppKey, AppState, BarApp, Step, next_step};
use apps::{Attention, group};

/// Large enough for a 22 dip icon on a screen at 200%.
const ICON_SIZE: IconSize = IconSize(48);

/// What is known about apps besides their windows.
pub struct KnownApps {
    pub pinned: Vec<AppId>,
    pub catalogue: Rc<Catalogue>,
    pub icons: Rc<AppIcons>,
    pub signs: Rc<AppSigns>,
}

/// What the applications were last built from.
struct Origin {
    pinned: Vec<AppId>,
    catalogue: Rc<Catalogue>,
    icons: IconsVersion,
    signs: Rc<AppSigns>,
}

impl Origin {
    fn is_same(&self, known: &KnownApps) -> bool {
        self.pinned == known.pinned
            && Rc::ptr_eq(&self.catalogue, &known.catalogue)
            && Rc::ptr_eq(&self.signs, &known.signs)
            && self.icons == known.icons.version()
    }
}

/// Follows the open windows and groups them by application.
pub struct Desktop {
    apps: Vec<BarApp>,
    windows: Vec<WindowInfo>,
    icons: HashMap<AppKey, Option<Image>>,
    origin: Option<Origin>,
    has_changed: Rc<Cell<bool>>,
    flashing: Rc<RefCell<HashSet<WindowId>>>,
    /// The windows of the last list.
    listed: Rc<RefCell<HashSet<WindowId>>>,
    _watcher: WindowWatcher,
    _flash: FlashWatcher,
}

impl Desktop {
    pub fn watch(waker: Waker) -> Result<Self> {
        let has_changed = Rc::new(Cell::new(true));
        let flag = Rc::clone(&has_changed);
        let tell = move || {
            // Windows reports changes in bursts: one wake-up covers them all.
            if !flag.replace(true) {
                waker.wake();
            }
        };
        let flashing: Rc<RefCell<HashSet<WindowId>>> = Rc::default();
        let (marked, tell_flash) = (Rc::clone(&flashing), tell.clone());
        let listed: Rc<RefCell<HashSet<WindowId>>> = Rc::default();
        let known = Rc::clone(&listed);
        Ok(Self {
            apps: Vec::new(),
            listed,
            windows: Vec::new(),
            icons: HashMap::new(),
            origin: None,
            has_changed,
            flashing,
            _watcher: windows_list::watch(move |change| {
                // Programs hide many windows that the bar never shows.
                let is_unknown = matches!(change, WindowChange::Vanished(window) if !known.borrow().contains(&window));
                if !is_unknown {
                    tell();
                }
            })?,
            _flash: flash::watch(move |window| {
                marked.borrow_mut().insert(window);
                tell_flash();
            })?,
        })
    }

    /// Reads the windows again if something changed since the last call.
    pub fn refresh(&mut self, painter: &Painter, known: KnownApps) -> Result<()> {
        let is_same = self
            .origin
            .as_ref()
            .is_some_and(|origin| origin.is_same(&known));
        if !self.has_changed.replace(false) && is_same {
            return Ok(());
        }
        self.windows = windows_list::list()?;
        self.listed
            .replace(self.windows.iter().map(|window| window.id).collect());
        let foreground = windows_list::foreground();
        self.forget_answered(foreground);
        let mut apps = {
            let flashing = self.flashing.borrow();
            let attention = Attention {
                foreground,
                flashing: &flashing,
                signs: &known.signs,
            };
            let pins = (known.pinned.as_slice(), &*known.catalogue);
            group(&self.apps, pins, &self.windows, &attention)
        };
        for app in &mut apps {
            app.icon = self.icon(painter, app, &known.icons)?;
        }
        self.icons
            .retain(|key, _| apps.iter().any(|app| app.key == *key));
        self.apps = apps;
        self.origin = Some(Origin {
            icons: known.icons.version(),
            pinned: known.pinned,
            catalogue: known.catalogue,
            signs: known.signs,
        });
        Ok(())
    }

    pub fn apps(&self) -> &[BarApp] {
        &self.apps
    }

    /// The open windows of an application, the last used first.
    pub fn windows_of<'a>(&'a self, app: &'a BarApp) -> impl Iterator<Item = &'a WindowInfo> {
        self.windows
            .iter()
            .filter(|window| app.windows.contains(&window.id))
    }

    /// A window stops asking once the user went to it, or closed it.
    fn forget_answered(&self, foreground: Option<WindowId>) {
        self.flashing.borrow_mut().retain(|window| {
            Some(*window) != foreground && self.windows.iter().any(|open| open.id == *window)
        });
    }

    /// The icon of the app, or `None` until it is loaded: a program that hangs must not hold the bar.
    fn icon(&mut self, painter: &Painter, app: &BarApp, icons: &AppIcons) -> Result<Option<Image>> {
        if let Some(id) = &app.id {
            let image = icons.image(painter, id)?;
            if image.is_some() || !icons.is_absent(id) {
                return Ok(image);
            }
        }
        if let Some(icon) = self.icons.get(&app.key) {
            return Ok(icon.clone());
        }
        let Some(window) = self.windows_of(app).next() else {
            return Ok(None);
        };
        // A program without an icon keeps its place in the bar, with a plain sign.
        let icon = window_icon(window, ICON_SIZE)
            .and_then(|icon| painter.image(&icon.pixels, icon.width, icon.height))
            .ok();
        self.icons.insert(app.key.clone(), icon.clone());
        Ok(icon)
    }
}

pub fn perform(step: Step) -> Result<()> {
    match step {
        Step::Minimise(window) => windows_list::minimise(window),
        Step::Show(window) => windows_list::focus(window),
    }
}
