//! Does what the user asked for with the bar.

use anyhow::Context;
use ledge_core::settings::Module;
use ledge_win::windows_list::{self, WindowId};

use super::{App, on_screen};
use crate::{
    bar::{BarRequest, position_of},
    desktop::{self, BarApp, Step},
    features::PanelKind,
};

impl App {
    pub(super) fn answer(&mut self, request: BarRequest) -> anyhow::Result<()> {
        let apps = &self.features.apps;
        match request {
            BarRequest::Activate(app) => return self.activate(&app),
            BarRequest::OpenMenu(app) => return self.open_app_menu(app),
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
            BarRequest::OpenFiles(app, files) => apps.open_files(&app, files),
            BarRequest::BringForward(app) => {
                if let Some(&window) = app.windows.first() {
                    // No flight: the user holds files.
                    windows_list::focus(window).context("cannot show a window")?;
                }
            }
            BarRequest::CopyCode => self.features.notifications().copy_latest_code(),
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
        // The menu of another app leaves while this one opens.
        self.panels.close_all();
        let origin = self.bar.as_ref().and_then(|bar| bar.icon_origin(&key));
        let view = self.features.view(PanelKind::AppMenu);
        let (Some(origin), Some(view)) = (origin, view) else {
            return Ok(());
        };
        let appearance = self.appearance(PanelKind::AppMenu)?;
        let shown = (PanelKind::AppMenu, view);
        let origin = on_screen(self.screen.as_ref(), origin);
        self.panels
            .open(&self.compositor, &origin, shown, appearance)?;
        // Windows may refuse the keyboard; the mouse still works.
        let _has_focus = self.panels.focus(PanelKind::AppMenu);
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
