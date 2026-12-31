//! Does what the user asked for with the bar.

use anyhow::Context;
use ledge_core::settings::Module;
use ledge_win::windows_list::{self, WindowId};

use super::{App, on_screen};
use crate::{
    bar::{Bar, BarRequest, PillKind, position_of},
    desktop::{self, BarApp, Step},
    features::PanelKind,
    panel::{Host, Origin},
};

impl App {
    pub(super) fn answer(&mut self, request: BarRequest) -> anyhow::Result<()> {
        let apps = &self.features.apps;
        match request {
            BarRequest::Activate(app) => return self.activate(&app),
            BarRequest::OpenMenu(app) => return self.open_app_menu(app),
            BarRequest::OpenPillMenu(pill) => return self.open_pill_menu(pill),
            BarRequest::ShowWindow(window) => return self.perform(Step::Show(window)),
            BarRequest::CloseWindow(window) => return close(window),
            BarRequest::TogglePanel(panel, pill) => return self.toggle_panel(panel, pill),
            BarRequest::UseStatus(action) => {
                let used = self.features.use_status(action);
                return used.context("cannot use a status icon");
            }
            BarRequest::UseDesktops(action) => {
                let used = self.features.desktops.run(action);
                return used.context("cannot use the desktops");
            }
            BarRequest::NewInstance(app) => apps.launch(&app),
            BarRequest::ChangeVolume(app, steps) => apps.change_volume(&app, steps),
            BarRequest::TurnVolume(steps) => self.features.turn_volume(steps),
            BarRequest::TurnLanguage(steps) => {
                let turned = self.features.turn_language(steps);
                return turned.context("cannot change the language of the keyboard");
            }
            BarRequest::OpenFiles(app, files) => apps.open_files(&app, files),
            BarRequest::PinFiles(files) => self.features.start.pin_files(&files),
            BarRequest::BringForward(app) => {
                if let Some(&window) = app.windows.first() {
                    // No flight: the user holds files.
                    windows_list::focus(window).context("cannot show a window")?;
                }
            }
            BarRequest::CopyCode => self.features.notifications().copy_latest_code(),
            BarRequest::ShowDesktop => self.features.show_desktop(),
            BarRequest::MovePill { moved, shown } => self.move_pill(moved, &shown),
        }
        Ok(())
    }

    /// Starts an app that is not running, or goes to its windows.
    fn activate(&self, app: &BarApp) -> anyhow::Result<()> {
        if let Some(step) = desktop::next_step(app, windows_list::foreground()) {
            return self.perform(step);
        }
        self.features.apps.launch(app);
        Ok(())
    }

    fn perform(&self, step: Step) -> anyhow::Result<()> {
        if self.features.window_motion.begin(step) {
            return Ok(());
        }
        desktop::perform(step).context("cannot switch window")
    }

    fn open_app_menu(&mut self, app: BarApp) -> anyhow::Result<()> {
        let key = app.key.clone();
        let is_other = self.features.apps.choose(app);
        if !is_other && self.panels.toggle(PanelKind::AppMenu) {
            return Ok(());
        }
        let Some(view) = self.features.view(PanelKind::AppMenu) else {
            return Ok(());
        };
        self.open_menu((PanelKind::AppMenu, view), |bar| bar.icon_origin(&key))
    }

    pub(super) fn open_pill_menu(&mut self, pill: PillKind) -> anyhow::Result<()> {
        let is_other = self.menu_pill.replace(pill) != Some(pill);
        if !is_other && self.panels.toggle(PanelKind::PillMenu) {
            return Ok(());
        }
        let shown = (PanelKind::PillMenu, self.features.pill_menu(pill));
        self.open_menu(shown, |bar| bar.origin(PanelKind::PillMenu, pill))
    }

    /// The menu of something else leaves while this one opens.
    fn open_menu(
        &mut self,
        shown: (PanelKind, Box<dyn Host>),
        find: impl FnOnce(&Bar) -> Option<Origin<'_>>,
    ) -> anyhow::Result<()> {
        self.panels.close_all();
        let kind = shown.0;
        let appearance = self.appearance(kind);
        let Some(origin) = self.bar.as_ref().and_then(find) else {
            return Ok(());
        };
        let place = on_screen(self.screen.as_ref(), origin);
        self.panels
            .open(&self.compositor, &place, shown, appearance)?;
        // Windows may refuse the keyboard; the mouse still works.
        let _has_focus = self.panels.focus(kind);
        Ok(())
    }

    fn move_pill(&self, moved: Module, shown: &[Module]) {
        self.preferences.change(|settings| {
            let position = position_of(moved, shown, settings.modules.as_slice());
            if let Some(position) = position {
                settings.modules.move_to(moved, position);
            }
        });
    }
}

/// Asks like the user would: the app can still ask what to save.
fn close(window: WindowId) -> anyhow::Result<()> {
    windows_list::close(window).context("cannot close a window")
}
