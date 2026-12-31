//! The phone panel: pairing, the state of the phone, its notifications and its messages.

use std::rc::Rc;

use ledge_phone::{Command, PairingCommand, PhoneRequest, Trust};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{
    Phone,
    device::{Device, Pairing},
    messages::MessageList,
    notifications::NotificationList,
    requests::{dismiss, list_messages, run_action},
    state_block::{draw_pairing, draw_state},
    worker::Request,
};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Slot, TextRole, Ui},
};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 640.0;
const SMALL: f32 = 260.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TITLE: f32 = 28.0;
const LINE: f32 = 20.0;
const HELP: f32 = 60.0;
const BUTTON: f32 = 36.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneAction {
    Select(usize),
    Pair,
    Accept,
    Reject,
    Unpair,
    Ring,
    SendFile,
    SendClipboard,
    CopyClipboard,
    Silence,
    OpenFolder,
    ShowNotifications,
    ShowMessages,
    ClearAll,
    Dismiss(usize),
    StartReply(usize),
    EditReply,
    SendReply,
    RunAction { notification: usize, action: usize },
    OpenThread(usize),
    CloseThread,
    EditMessage,
    SendMessage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Notifications,
    Messages,
}

pub struct PhoneView {
    phone: Rc<Phone>,
    /// As they were last drawn, so that a click finds what it was made on.
    devices: Vec<Device>,
    problem: Option<String>,
    selected: usize,
    tab: Tab,
    notifications: NotificationList,
    messages: MessageList,
    seen: u64,
}

impl PhoneView {
    pub fn new(phone: Rc<Phone>) -> Self {
        phone.worker.request(Request::Announce);
        let mut view = Self {
            seen: phone.revision.get(),
            phone,
            devices: Vec::new(),
            problem: None,
            selected: 0,
            tab: Tab::Notifications,
            notifications: NotificationList::default(),
            messages: MessageList::default(),
        };
        view.update();
        view
    }

    fn update(&mut self) {
        self.phone.mark_seen();
        let state = self.phone.state.borrow();
        self.devices.clone_from(&state.devices);
        self.problem.clone_from(&state.problem);
        self.selected = self.selected.min(self.devices.len().saturating_sub(1));
    }

    fn device(&self) -> Option<&Device> {
        self.devices.get(self.selected)
    }

    fn is_large(&self) -> bool {
        self.device()
            .is_some_and(|device| device.trust == Trust::Paired)
    }

    fn draw_empty(&self, ui: &mut Ui<'_, '_, PhoneAction>, rows: &mut Rows) -> Result<()> {
        ui.text("Phone", rows.row(TITLE), TextRole::BodyStrong)?;
        let help = self.problem.as_deref().unwrap_or(
            "No phone is near. Install KDE Connect on it, open it, and put it on the same network as this computer.",
        );
        ui.canvas.alert(self.problem.as_deref().unwrap_or_default());
        ui.paragraph(help, rows.row(2.0 * HELP))
    }

    fn draw_header(&self, ui: &mut Ui<'_, '_, PhoneAction>, rows: &mut Rows) -> Result<()> {
        if self.devices.len() < 2 {
            return Ok(());
        }
        let row = rows.row(BUTTON);
        let share: f32 = self.devices.iter().map(|_| 1.0).sum();
        let width = row.width / share;
        let mut left = row.x;
        for (index, device) in self.devices.iter().enumerate() {
            let slot = Slot {
                area: Rect::new(left, row.y, width, row.height),
                name: &device.name,
                action: PhoneAction::Select(index),
            };
            ui.segment(slot, index == self.selected)?;
            left += width;
        }
        Ok(())
    }

    fn draw_tabs(&self, ui: &mut Ui<'_, '_, PhoneAction>, row: Rect) -> Result<()> {
        let width = (row.width - GAP) / 3.0;
        let place = |left| Rect::new(left, row.y, width, row.height);
        let tabs = [
            (
                "Notifications",
                PhoneAction::ShowNotifications,
                Tab::Notifications,
            ),
            ("Messages", PhoneAction::ShowMessages, Tab::Messages),
        ];
        let mut left = row.x;
        for (name, action, tab) in tabs {
            let area = place(left);
            ui.segment(Slot { area, name, action }, self.tab == tab)?;
            left = area.right();
        }
        if self.tab == Tab::Notifications {
            ui.button(Slot {
                area: place(left + GAP),
                name: "Clear all",
                action: PhoneAction::ClearAll,
            })?;
        }
        Ok(())
    }

    fn act_on_phone(&mut self, action: PhoneAction) {
        let Some(device) = self.devices.get(self.selected) else {
            return;
        };
        let id = &device.id;
        let pair = |command| self.phone.send(id, Command::Pairing(command));
        match action {
            PhoneAction::Pair => pair(PairingCommand::Start),
            PhoneAction::Accept => {
                if let Pairing::AskedByPhone(key) = &device.pairing {
                    pair(PairingCommand::Accept(key.clone()));
                }
            }
            PhoneAction::Reject => pair(PairingCommand::Reject),
            PhoneAction::Unpair => pair(PairingCommand::Unpair),
            PhoneAction::Ring => self.phone.ask(id, PhoneRequest::Ring),
            PhoneAction::SendFile => self.phone.worker.request(Request::PickFile(id.clone())),
            PhoneAction::SendClipboard => self.phone.send_clipboard(id),
            PhoneAction::CopyClipboard => self.phone.copy_clipboard(id),
            PhoneAction::Silence => self.phone.silence(id),
            PhoneAction::OpenFolder => self.phone.worker.request(Request::OpenFolder),
            other => self.act_on_content(other),
        }
    }

    fn act_on_content(&mut self, action: PhoneAction) {
        let Some(device) = self.devices.get(self.selected) else {
            return;
        };
        let requests = match action {
            PhoneAction::ShowMessages => {
                self.tab = Tab::Messages;
                vec![PhoneRequest::ListThreads]
            }
            PhoneAction::ClearAll => device.notifications.iter().filter_map(dismiss).collect(),
            PhoneAction::Dismiss(index) => {
                let shown = device.notifications.get(index);
                shown.and_then(dismiss).into_iter().collect()
            }
            PhoneAction::StartReply(index) => {
                self.notifications
                    .start_answer(device.notifications.get(index));
                Vec::new()
            }
            PhoneAction::RunAction {
                notification,
                action,
            } => run_action(device, notification, action)
                .into_iter()
                .collect(),
            PhoneAction::OpenThread(index) => {
                let thread = device.threads().get(index).map(|last| last.thread);
                self.messages.show(thread);
                thread.map(list_messages).into_iter().collect()
            }
            PhoneAction::SendReply => self.notifications.take_answer().into_iter().collect(),
            PhoneAction::SendMessage => self.messages.take_answer(device).into_iter().collect(),
            _ => Vec::new(),
        };
        for request in requests {
            self.phone.ask(&device.id, request);
        }
    }
}

impl View for PhoneView {
    type Action = PhoneAction;

    fn name(&self) -> &'static str {
        "Ledge phone"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: WIDTH,
            height: if self.is_large() { HEIGHT } else { SMALL },
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, PhoneAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        let Some(device) = self.devices.get(self.selected) else {
            return self.draw_empty(ui, &mut rows);
        };
        self.draw_header(ui, &mut rows)?;
        ui.text(&device.name, rows.row(TITLE), TextRole::BodyStrong)?;
        ui.note(&device.status(), rows.row(LINE), Align::Left)?;
        if device.trust == Trust::Unpaired {
            return draw_pairing(ui, &mut rows, device);
        }
        draw_state(ui, &mut rows, device)?;
        self.draw_tabs(ui, rows.row(BUTTON))?;
        let rest = rows.rest();
        match self.tab {
            Tab::Notifications => self.notifications.draw(ui, rest, &device.notifications),
            Tab::Messages => self.messages.draw(ui, rest, device),
        }
    }

    fn act(&mut self, action: PhoneAction, gesture: Gesture) -> Response {
        let is_edited = match action {
            PhoneAction::EditReply => self.notifications.edit(gesture),
            PhoneAction::EditMessage => self.messages.edit(gesture),
            _ => gesture == Gesture::Click,
        };
        if !is_edited {
            return Response::Ignored;
        }
        match action {
            PhoneAction::EditReply | PhoneAction::EditMessage => return Response::Redraw,
            PhoneAction::Select(index) => {
                self.selected = index;
                self.messages.show(None);
                self.notifications.start_answer(None);
            }
            PhoneAction::ShowNotifications => self.tab = Tab::Notifications,
            PhoneAction::CloseThread => self.messages.show(None),
            other => self.act_on_phone(other),
        }
        self.update();
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match (press.key, self.tab) {
            (Key::Enter, Tab::Messages) => self.act_on_content(PhoneAction::SendMessage),
            (Key::Enter, Tab::Notifications) => self.act_on_content(PhoneAction::SendReply),
            (Key::Escape, Tab::Messages) if self.messages.open.is_some() => {
                self.messages.show(None);
            }
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        let scroll = match self.tab {
            Tab::Notifications => &mut self.notifications.scroll,
            Tab::Messages => &mut self.messages.scroll,
        };
        if scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.phone.revision.get();
        let has_changed = std::mem::replace(&mut self.seen, latest) != latest;
        if has_changed {
            self.update();
        }
        has_changed
    }
}
