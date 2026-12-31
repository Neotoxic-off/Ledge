//! What the user does with the bar, and what it asks of the application.

use std::{path::PathBuf, time::Instant};

use ledge_core::settings::Module;
use ledge_win::{
    automation::Assist,
    surface::{Input, SurfaceId},
    windows_list::WindowId,
};

use super::{
    Bar, PillKind,
    content::{Content, PillAction},
    desktops::DesktopAction,
    dragging::Dragged,
    preview::CardAction,
    status::StatusAction,
};
use crate::{
    desktop::{AppKey, BarApp},
    features::PanelKind,
};

/// What the user asked for.
pub enum BarRequest {
    Activate(BarApp),
    NewInstance(BarApp),
    OpenMenu(BarApp),
    OpenPillMenu(PillKind),
    /// The wheel turned; positive steps go up.
    TurnVolume(f32),
    TurnLanguage(f32),
    /// The wheel turned over an app with Ctrl.
    ChangeVolume(BarApp, f32),
    OpenFiles(BarApp, Vec<PathBuf>),
    /// Programs or shortcuts were dropped between the apps.
    PinFiles(Vec<PathBuf>),
    /// Files wait over the icon of an app.
    BringForward(BarApp),
    ShowWindow(WindowId),
    CloseWindow(WindowId),
    CopyCode,
    ShowDesktop,
    /// A pill was moved; the modules that are visible, in their new order.
    MovePill {
        moved: Module,
        shown: Vec<Module>,
    },
    /// Open or close a panel next to the pill that asked for it.
    TogglePanel(PanelKind, PillKind),
    UseStatus(StatusAction),
    UseDesktops(DesktopAction),
}

impl Bar {
    pub fn handle(&mut self, surface: SurfaceId, input: Input) -> Option<BarRequest> {
        if input == Input::ReservationMoved {
            self.reserve_space();
        }
        if self.brink.id() == surface && matches!(input, Input::Move { .. }) {
            self.call_back();
        }
        if self.banner.id() == surface {
            self.banner.handle(input);
        }
        if self.preview.id() == surface {
            return self.use_preview(input);
        }
        let index = self.pills.iter().position(|pill| pill.id() == surface)?;
        match input {
            Input::Key(press) => return self.press_key(press),
            Input::FocusLost => {
                self.lose_keyboard(self.pills[index].kind);
                return None;
            }
            Input::Assist(Assist::Focus(id)) => {
                self.focus_node(index, id);
                return None;
            }
            _ => {}
        }
        match self.follow_hand(index, input) {
            Dragged::Nothing => {}
            Dragged::Moving => return None,
            Dragged::Dropped { moved, shown } => {
                return Some(BarRequest::MovePill { moved, shown });
            }
        }
        self.follow_pointer(index, input)
    }

    fn follow_pointer(&mut self, index: usize, input: Input) -> Option<BarRequest> {
        let action = self.pills[index].handle(input);
        match input {
            Input::Move { .. } | Input::Leave => {
                let app = match self.pills[index].pointed() {
                    Some(PillAction::ActivateApp(app)) => self.app_number(app),
                    _ => None,
                };
                let now = Instant::now();
                self.hover.point(app.map(|app| app.key), now);
                self.hint.point(self.pills[index].hint(), now);
            }
            Input::Release { .. } => {
                self.hover.dismiss();
                self.hint.dismiss();
            }
            _ => {}
        }
        self.request(self.pills[index].kind, action?)
    }

    /// The icon of an app that starts hops until its window is there.
    fn hop(&mut self, app: AppKey) {
        let pill = self
            .pills
            .iter_mut()
            .find(|pill| pill.kind == PillKind::Apps);
        if let Some(pill) = pill {
            pill.start_hopping(app);
        }
    }

    fn use_preview(&mut self, input: Input) -> Option<BarRequest> {
        match input {
            Input::Move { .. } => self.hover.hold(),
            Input::Leave => self.hover.point(None, Instant::now()),
            _ => {}
        }
        match self.preview.handle(input)? {
            CardAction::Show(window) => {
                self.hover.dismiss();
                Some(BarRequest::ShowWindow(window))
            }
            CardAction::Close(window) => Some(BarRequest::CloseWindow(window)),
        }
    }

    pub(super) fn request(&mut self, pill: PillKind, action: PillAction) -> Option<BarRequest> {
        match action {
            PillAction::ActivateApp(index) => {
                let app = self.app_number(index)?;
                if app.windows.is_empty() {
                    self.hop(app.key.clone());
                }
                Some(BarRequest::Activate(app))
            }
            PillAction::NewInstance(index) => self.app_number(index).map(BarRequest::NewInstance),
            PillAction::OpenPillMenu => Some(BarRequest::OpenPillMenu(pill)),
            PillAction::OpenMenu(index) => self.app_number(index).map(BarRequest::OpenMenu),
            PillAction::ChangeVolume(index, steps) => self
                .app_number(index)
                .map(|app| BarRequest::ChangeVolume(app, steps)),
            PillAction::TurnVolume(steps) => Some(BarRequest::TurnVolume(steps)),
            PillAction::TurnLanguage(steps) => Some(BarRequest::TurnLanguage(steps)),
            PillAction::ToggleTray => {
                self.is_tray_open = !self.is_tray_open;
                None
            }
            PillAction::CopyCode => Some(BarRequest::CopyCode),
            PillAction::ShowDesktop => Some(BarRequest::ShowDesktop),
            PillAction::Status(action) => Some(BarRequest::UseStatus(action)),
            PillAction::Desktops(action) => Some(BarRequest::UseDesktops(action)),
            PillAction::TogglePanel(panel) => Some(BarRequest::TogglePanel(panel, pill)),
        }
    }

    /// The app at this position in the pill.
    pub(super) fn app_number(&self, index: usize) -> Option<BarApp> {
        self.apps().get(index).cloned()
    }

    pub(super) fn app(&self, is_wanted: impl Fn(&BarApp) -> bool) -> Option<BarApp> {
        self.apps().iter().find(|app| is_wanted(app)).cloned()
    }

    fn apps(&self) -> &[BarApp] {
        let contents = self.pills.iter().filter_map(|pill| pill.content());
        let mut apps = contents.filter_map(|content| match content {
            Content::Apps(shown) => Some(shown.apps.as_slice()),
            _ => None,
        });
        apps.next().unwrap_or_default()
    }
}
