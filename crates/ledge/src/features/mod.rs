//! What Ledge can do, one folder per feature.
//!
//! Each folder holds a state fed by a worker, and the view that shows it. The state is shared
//! through an `Rc`: the interface runs on one thread.

mod activity;
mod ai_usage;
mod app_signs;
mod apps;
mod calculator;
mod calendar;
mod context_menu;
mod date;
mod day;
mod desktops;
mod devices;
mod discord;
mod document;
mod downloads;
mod input_language;
mod listening;
mod look;
mod mail;
mod meters;
mod music;
mod notes;
mod notifications;
mod outbox;
mod phone;
mod pill_menu;
mod placement;
mod pointers;
mod power;
mod quick;
mod session;
mod settings;
mod signs;
mod sound;
mod spaces;
mod start;
mod switcher;
mod tiling;
mod timer;
mod tools;
mod tray;
mod tray_pins;
mod updates;
mod views;
mod window_motion;
mod windows;

use std::{path::Path, rc::Rc};

use jiff::civil::DateTime;
use ledge_core::settings::{Feature, Module};
use ledge_win::{
    Result,
    audio::{Cue, play_cue},
    canvas::Painter,
    ease_of_access::EaseOfAccess,
    shell::Waker,
    surface::Compositor,
};

/// The panels are named after their settings.
pub use ledge_core::settings::Panel as PanelKind;
pub use outbox::Request;

use crate::{
    alarm::Alarm,
    desktop::KnownApps,
    hour,
    kept::Kept,
    panel::{Appearance, allowed_motion},
    preferences::Preferences,
};
use activity::Activity;
use ai_usage::AiUsage;
pub use app_signs::{AppSigns, Badge, WindowSign};
pub use apps::Readout;
use apps::{AppMenuView, Apps};
use calculator::Calculator;
use calendar::{Due, Planner};
use context_menu::{ContextMenu, Stage};
pub use desktops::DesktopCommand;
use desktops::Desktops;
use discord::Calls;
use downloads::Downloads;
use input_language::InputLanguages;
use look::Looks;
use mail::Mail;
use music::Music;
use notes::Notes;
pub use notifications::{Banner, Notice, Notifications, Unseen};
use outbox::Outbox;
use phone::Phone;
use placement::Opener;
pub use placement::{AppIcons, Catalogue, IconsVersion, caption};
use pointers::Pointers;
use power::Power;
use quick::{Partners, Quick};
use session::Session;
use settings::StartupEntry;
use sound::Sound;
use spaces::Spaces;
use start::Start;
pub use switcher::Switcher;
pub use tiling::{DropZone, TabStrips, TileCommand, TileStep, go_to};
use timer::Timers;
use tray::Tray;
pub use tray::TrayItem;
pub use tray_pins::{Pinning, unfolded};
pub use updates::RESTARTED;
use updates::Updates;
use window_motion::WindowMotion;
use windows::Windows;
pub use windows::{ActiveCommand, Filling, WindowCommand};

/// The state of every feature.
pub struct Features {
    pub alarm: Rc<Alarm>,
    pub apps: Rc<Apps>,
    pub desktops: Desktops,
    preferences: Rc<Preferences>,
    notifications: Rc<Notifications>,
    outbox: Rc<Outbox>,
    pointers: Pointers,
    power: Rc<Power>,
    quick: Rc<Quick>,
    sound: Rc<Sound>,
    tray: Rc<Tray>,
    pub context_menu: ContextMenu,
    pub window_motion: WindowMotion,
    pub looks: Rc<Looks>,
    calls: Rc<Calls>,
    downloads: Rc<Downloads>,
    mail: Rc<Mail>,
    music: Rc<Music>,
    phone: Rc<Phone>,
    updates: Rc<Updates>,
    pub icons: Rc<AppIcons>,
    opener: Rc<Opener>,
    pub spaces: Rc<Spaces>,
    pub session: Rc<Session>,
    pub windows: Windows,
    pub start: Rc<Start>,
    planner: Rc<Planner>,
    timers: Rc<Timers>,
    activity: Rc<Activity>,
    languages: InputLanguages,
    notes: Rc<Notes>,
    calculator: Rc<Calculator>,
    ai_usage: Rc<AiUsage>,
    startup: Rc<StartupEntry>,
}

impl Features {
    /// The features keep their files in `folder`.
    pub fn start(
        folder: &Path,
        waker: Waker,
        preferences: Rc<Preferences>,
    ) -> anyhow::Result<Self> {
        let partners = start_partners(folder, waker, &preferences)?;
        let (kept, alarm) = (|file| folder.join(file), Rc::new(Alarm::start(waker)));
        let (opener, spaces) = start_spaces(folder, waker);
        Ok(Self {
            windows: Windows::start(folder, waker, &preferences)?,
            apps: Rc::new(Apps::start(waker, &preferences, &spaces, &alarm)),
            spaces,
            session: Rc::new(Session::start(folder, waker, &preferences, &opener)?),
            opener,
            icons: Rc::new(AppIcons::start(waker)),
            context_menu: ContextMenu::new(waker, Rc::clone(&preferences)),
            window_motion: WindowMotion::new(waker),
            looks: Rc::new(Looks::start(waker, &preferences)),
            quick: Rc::new(Quick::start(waker, folder, partners.clone())),
            notifications: partners.notifications,
            pointers: Pointers::new(kept("pointer.ani")),
            power: Rc::new(Power::start(waker)),
            sound: partners.sound,
            tray: partners.tray,
            desktops: Desktops::new(waker),
            calls: Rc::new(Calls::start(waker, Kept::in_file(kept("discord.json")))),
            downloads: Rc::new(Downloads::start(waker, folder)),
            mail: Rc::new(Mail::start(waker, Kept::in_file(kept("mail.json")))),
            music: Rc::new(Music::start(waker)),
            phone: Rc::new(Phone::start(waker, kept("phones.json"))),
            updates: Rc::new(Updates::start(waker)),
            start: Rc::new(Start::open(folder, waker, &preferences)),
            planner: Rc::new(Planner::open(folder, waker)),
            timers: Rc::new(Timers::new(Rc::clone(&partners.outbox), Rc::clone(&alarm))),
            activity: Rc::new(Activity::start(waker)),
            languages: InputLanguages::default(),
            alarm,
            notes: Rc::new(Notes::start(folder, waker)),
            calculator: Rc::new(Calculator::open(folder, waker)),
            ai_usage: Rc::new(AiUsage::start(waker)),
            startup: Rc::new(StartupEntry::start(waker)),
            preferences,
            outbox: partners.outbox,
        })
    }

    /// The switcher has its own window, so the application holds it.
    pub fn switcher(&self, waker: Waker) -> Switcher {
        let (preferences, icons) = (Rc::clone(&self.preferences), Rc::clone(&self.icons));
        Switcher::start(waker, preferences, icons)
    }

    /// Takes what the workers reported.
    pub fn poll(&self) {
        self.calls.poll();
        self.desktops.poll();
        self.downloads.poll();
        self.mail.poll();
        self.music.poll();
        self.phone.poll();
        self.sound.poll();
        self.quick.poll();
        self.power.poll();
        self.notifications.poll();
        self.context_menu.poll();
        self.updates.poll();
        self.icons.poll();
        self.looks.poll();
        self.windows.poll();
        self.windows.tiling.poll();
        self.opener.poll();
        self.spaces.poll();
        self.session.poll();
        self.start.poll();
        self.timers.poll();
        self.notes.poll();
        self.activity.poll();
        self.ai_usage.poll();
        self.startup.poll();
        self.apps.poll();
        self.notifications.follow_space(self.spaces.notifications());
    }

    /// What the bar must know about apps besides their windows.
    pub fn known_apps(&self) -> KnownApps {
        KnownApps {
            pinned: self.preferences.get().pinned_apps.clone(),
            catalogue: self.spaces.catalogue(),
            icons: Rc::clone(&self.icons),
            signs: self.tray.signs(),
        }
    }

    pub fn notifications(&self) -> &Notifications {
        &self.notifications
    }

    /// Looks at the clock: call it every few seconds.
    pub fn tick(&self, now: DateTime) {
        hour::follow_windows();
        self.windows.tidy();
        self.languages.count();
        let (has_timer, has_calendar) = {
            let settings = self.preferences.get();
            (
                tools::is_available(PanelKind::Timer, &settings),
                tools::is_available(PanelKind::Calendar, &settings),
            )
        };
        self.phone.share_clipboard();
        self.timers.limit_ringing();
        if !has_timer && self.timers.timer().is_some() {
            self.timers.cancel();
        }
        if !has_timer && !has_calendar {
            return;
        }
        let Due {
            mut alarms,
            mut others,
        } = self.planner.poll(now);
        if has_timer && let Some(alarm) = alarms.pop() {
            self.timers.ring(alarm.title);
        }
        // One alarm rings at a time. The others, and all of them without the clock, are announced
        // like reminders instead of being lost.
        others.extend(alarms);
        if others.is_empty() {
            return;
        }
        // They wait in the calendar, even while it is switched off.
        self.planner.announce(others);
        if has_calendar {
            if let Err(error) = play_cue(Cue::Reminder) {
                eprintln!("ledge: cannot play the sound of a reminder: {error}");
            }
            self.outbox.push(Request::Show(PanelKind::Calendar));
        }
    }

    /// What the features ask for since the last call.
    pub fn requests(&self) -> Vec<Request> {
        self.outbox.take()
    }

    /// Applies the switches that act on Windows itself or on a worker.
    pub fn follow_settings(&self, painter: &Painter, scale: f32, ease: EaseOfAccess) -> Result<()> {
        let settings = self.preferences.get();
        self.looks.follow();
        self.desktops
            .follow(settings.modules.switch(Module::Desktops));
        self.activity.devices.follow(&settings.modules);
        self.start.follow(settings.feature(Feature::Search));
        self.calls.follow(settings.feature(Feature::Call));
        self.downloads.follow(settings.feature(Feature::Downloads));
        self.updates.follow(settings.feature(Feature::Updates));
        self.mail.follow(settings.feature(Feature::Mail));
        self.music.follow(settings.feature(Feature::Music));
        self.phone
            .follow(settings.feature(Feature::Phone), settings.clipboard_sync);
        self.notifications
            .follow(settings.feature(Feature::Notifications));
        self.tray.follow(settings.feature(Feature::Tray), painter);
        let motion = allowed_motion(settings.look.motion, ease);
        self.context_menu
            .follow(settings.feature(Feature::ContextMenu));
        self.window_motion
            .follow(settings.feature(Feature::WindowAnimations), motion);
        self.windows.tiling.follow(&settings);
        self.windows.follow(&settings);
        let pointers = (settings.feature(Feature::Pointers), motion);
        self.pointers.follow(pointers, painter, scale)
    }

    /// Moves what floats outside the panels. Returns true while another frame is needed.
    pub fn animate(&self, compositor: &Compositor, painter: &Painter, ease: EaseOfAccess) -> bool {
        let is_menu_moving = self.context_menu.animate(&Stage {
            compositor,
            painter,
            appearance: Appearance::new(&self.preferences.get().look, PanelKind::ContextMenu, ease),
        });
        self.windows.animate(compositor);
        self.window_motion.animate() || is_menu_moving
    }
}

/// What the quick settings share with the bar and with the other panels.
fn start_partners(
    folder: &Path,
    waker: Waker,
    preferences: &Rc<Preferences>,
) -> anyhow::Result<Partners> {
    let notifications = Notifications::start(waker, folder, Rc::clone(preferences));
    Ok(Partners {
        sound: Rc::new(Sound::start(waker)?),
        notifications: Rc::new(notifications),
        outbox: Rc::default(),
        tray: Rc::new(Tray::new(waker)),
        preferences: Rc::clone(preferences),
    })
}

fn start_spaces(folder: &Path, waker: Waker) -> (Rc<Opener>, Rc<Spaces>) {
    let opener = Rc::new(Opener::start(waker));
    let spaces = Spaces::start(folder, waker, Rc::clone(&opener));
    // shortcut: the names of the apps are read once, read them again when an app is installed.
    spaces.read_catalogue();
    (opener, Rc::new(spaces))
}
