//! The view of each panel.

use std::rc::Rc;

use jiff::ZonedDateTime;

use super::{
    AppMenuView, Features, PanelKind,
    activity::{ActivityView, Part},
    ai_usage::AiUsageView,
    calculator::CalculatorView,
    calendar::CalendarView,
    day::{DaySources, DayView},
    devices::{Device, DevicesView},
    discord::CallView,
    downloads::DownloadsView,
    input_language::LanguagesView,
    look::LookView,
    mail::MailView,
    music::MusicView,
    notes::NotesView,
    notifications::NotificationsView,
    phone::PhoneView,
    pill_menu::PillMenuView,
    power::PowerView,
    quick::QuickView,
    session::SessionView,
    settings::SettingsView,
    sound::SoundView,
    spaces::SpacesView,
    start::StartView,
    tiling::TilingView,
    timer::TimerView,
    tools::is_available,
    updates::UpdatesView,
};
use crate::{
    bar::PillKind,
    panel::{Host, Hosted},
};

impl Features {
    /// `None` for a panel that has no view, or that is switched off.
    pub fn view(&self, kind: PanelKind) -> Option<Box<dyn Host>> {
        if !is_available(kind, &self.preferences.get()) {
            return None;
        }
        self.own_view(kind)
            .or_else(|| self.connected_view(kind))
            .or_else(|| self.windows_view(kind))
    }

    /// The menu of a pill, which must be known to open it.
    pub fn pill_menu(&self, pill: PillKind) -> Box<dyn Host> {
        let shared = (Rc::clone(&self.preferences), Rc::clone(&self.outbox));
        Hosted::boxed(PillMenuView::new(pill, Rc::clone(&self.activity), shared))
    }

    /// The tools of Ledge itself.
    fn own_view(&self, kind: PanelKind) -> Option<Box<dyn Host>> {
        let now = ZonedDateTime::now().datetime();
        let view = match kind {
            PanelKind::AiUsage => Hosted::boxed(AiUsageView::new(Rc::clone(&self.ai_usage))),
            PanelKind::Calculator => {
                Hosted::boxed(CalculatorView::new(Rc::clone(&self.calculator)))
            }
            PanelKind::Notes => Hosted::boxed(NotesView::new(Rc::clone(&self.notes))),
            PanelKind::Settings => Hosted::boxed(SettingsView::new(
                Rc::clone(&self.preferences),
                Rc::clone(&self.startup),
                Rc::clone(&self.outbox),
            )),
            PanelKind::Start => Hosted::boxed(StartView::new(Rc::clone(&self.start))),
            PanelKind::Timer => Hosted::boxed(TimerView::new(
                Rc::clone(&self.timers),
                Rc::clone(&self.planner),
            )),
            PanelKind::YourDay => Hosted::boxed(DayView::new(self.day_sources(), now)),
            PanelKind::Calendar => Hosted::boxed(CalendarView::new(Rc::clone(&self.planner), now)),
            PanelKind::Look => Hosted::boxed(LookView::new(
                Rc::clone(&self.preferences),
                Rc::clone(&self.looks),
            )),
            _ => return None,
        };
        Some(view)
    }

    /// What comes from other programs, devices and servers.
    fn connected_view(&self, kind: PanelKind) -> Option<Box<dyn Host>> {
        let view = match kind {
            PanelKind::AppMenu => Hosted::boxed(AppMenuView::new(Rc::clone(&self.apps))?),
            PanelKind::Call => Hosted::boxed(CallView::new(Rc::clone(&self.calls))),
            PanelKind::Downloads => Hosted::boxed(DownloadsView::new(Rc::clone(&self.downloads))),
            PanelKind::Mail => Hosted::boxed(MailView::new(Rc::clone(&self.mail))),
            PanelKind::Music => Hosted::boxed(MusicView::new(
                Rc::clone(&self.music),
                Rc::clone(&self.preferences),
            )),
            PanelKind::Phone => Hosted::boxed(PhoneView::new(Rc::clone(&self.phone))),
            PanelKind::Updates => Hosted::boxed(UpdatesView::new(Rc::clone(&self.updates))),
            _ => return None,
        };
        Some(view)
    }

    /// The state of Windows and of its windows.
    fn windows_view(&self, kind: PanelKind) -> Option<Box<dyn Host>> {
        let view = match kind {
            PanelKind::Notifications => {
                Hosted::boxed(NotificationsView::new(Rc::clone(&self.notifications)))
            }
            PanelKind::Processor => self.activity_view(Part::Processor),
            PanelKind::Memory => self.activity_view(Part::Memory),
            PanelKind::Graphics => self.devices_view(Device::Graphics),
            PanelKind::Disks => self.devices_view(Device::Disks),
            PanelKind::Network => self.devices_view(Device::Network),
            PanelKind::Languages => Hosted::boxed(LanguagesView::new(Rc::clone(&self.quick))),
            PanelKind::Power => Hosted::boxed(PowerView::new(Rc::clone(&self.power))),
            PanelKind::QuickSettings => Hosted::boxed(QuickView::new(Rc::clone(&self.quick))),
            PanelKind::Sound => Hosted::boxed(SoundView::new(Rc::clone(&self.sound))),
            PanelKind::Spaces => Hosted::boxed(SpacesView::new(
                Rc::clone(&self.spaces),
                Rc::clone(&self.opener),
                Rc::clone(&self.icons),
            )),
            PanelKind::Session => Hosted::boxed(SessionView::new(
                Rc::clone(&self.session),
                Rc::clone(&self.icons),
            )?),
            PanelKind::Tiling => Hosted::boxed(TilingView::new(
                Rc::clone(&self.windows.tiling),
                Rc::clone(&self.icons),
                Rc::clone(&self.preferences),
            )?),
            _ => return None,
        };
        Some(view)
    }

    fn activity_view(&self, part: Part) -> Box<dyn Host> {
        let (activity, icons) = (Rc::clone(&self.activity), Rc::clone(&self.icons));
        Hosted::boxed(ActivityView::new(activity, icons, part))
    }

    fn devices_view(&self, device: Device) -> Box<dyn Host> {
        Hosted::boxed(DevicesView::new(Rc::clone(&self.activity.devices), device))
    }

    fn day_sources(&self) -> DaySources {
        DaySources {
            planner: Rc::clone(&self.planner),
            timers: Rc::clone(&self.timers),
            preferences: Rc::clone(&self.preferences),
            outbox: Rc::clone(&self.outbox),
            notifications: Rc::clone(&self.notifications),
            music: Rc::clone(&self.music),
        }
    }
}
