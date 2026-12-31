//! The notifications panel.

use std::rc::Rc;

use ledge_win::{
    Result,
    canvas::{Align, Rect, TextStyle},
    notifications::{NotificationAccess, ToastId},
};

use super::{Notice, Notifications, Undo};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const WIDTH: f32 = 400.0;
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const TOGGLE: f32 = 40.0;
const GROUP: f32 = 28.0;
const ROW: f32 = 80.0;
const CODE_ROW: f32 = 48.0;
const FOOT: f32 = 40.0;
const GAP: f32 = 4.0;
const LINE: f32 = 20.0;
const INSET: f32 = 12.0;
const CLOSE_WIDTH: f32 = 40.0;
const COPY_WIDTH: f32 = 96.0;
const CODE_SIZE: f32 = 28.0;
const MAX_LIST: f32 = 480.0;
/// Enough notches to reach the end of any list.
const TO_THE_END: f32 = -100_000.0;
const CLOSE_ICON: char = '\u{E711}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeAction {
    Open(ToastId),
    Dismiss(ToastId),
    CopyCode(ToastId),
    ClearAll,
    Undo,
    ToggleQuiet,
    AskWindows,
    OpenWindowsSettings,
}

pub struct NotificationsView {
    notifications: Rc<Notifications>,
    notices: Vec<Notice>,
    scroll: Scroll,
    /// The newest notice is at the bottom: the list starts there.
    is_new: bool,
}

impl NotificationsView {
    pub fn new(notifications: Rc<Notifications>) -> Self {
        notifications.check_access();
        notifications.mark_seen();
        Self {
            notices: notifications.notices(),
            notifications,
            scroll: Scroll::default(),
            is_new: true,
        }
    }

    fn list_height(&self) -> f32 {
        let groups = groups(&self.notices).map(|_| GROUP + GAP);
        let rows = self.notices.iter().map(|notice| height_of(notice) + GAP);
        groups.chain(rows).sum()
    }

    /// The sentence shown instead of the list, and what to do about it.
    fn message(&self) -> Option<(&'static str, Option<(&'static str, NoticeAction)>)> {
        match self.notifications.access() {
            Some(NotificationAccess::Denied) => Some((
                "Windows does not let Ledge read the notifications.",
                Some(("Open Windows settings", NoticeAction::OpenWindowsSettings)),
            )),
            Some(NotificationAccess::Unspecified) => Some((
                "Ledge needs your permission to show the notifications.",
                Some(("Ask Windows", NoticeAction::AskWindows)),
            )),
            None => Some(("Waiting for Windows.", None)),
            Some(NotificationAccess::Allowed) if self.notices.is_empty() => {
                Some(("No notifications.", None))
            }
            Some(NotificationAccess::Allowed) => None,
        }
    }

    fn body_height(&self) -> f32 {
        match self.message() {
            Some((_, Some(_))) => 2.0 * FOOT + GAP,
            Some((_, None)) => FOOT,
            None => self.list_height().min(MAX_LIST),
        }
    }

    fn foot(&self) -> Option<(&'static str, NoticeAction)> {
        match self.notifications.undo_state() {
            Undo::Possible => Some(("Undo clear all", NoticeAction::Undo)),
            Undo::Nothing if self.notices.is_empty() => None,
            Undo::Nothing => Some(("Clear all", NoticeAction::ClearAll)),
        }
    }

    fn draw_list(&mut self, ui: &mut Ui<'_, '_, NoticeAction>, area: Rect) -> Result<()> {
        let height = self.list_height();
        if self.is_new {
            self.scroll.fit(area.height, height);
            self.scroll.turn(TO_THE_END);
            self.is_new = false;
        }
        let (notices, copied) = (&self.notices, self.notifications.copied());
        ui.scrolled(area, height, &mut self.scroll, |ui, content| {
            let mut rows = Rows::new(content, GAP);
            groups(notices).try_for_each(|group| {
                if let Some(first) = group.first() {
                    ui.note(&first.app_name, rows.row(GROUP), Align::Left)?;
                }
                group.iter().try_for_each(|notice| {
                    let row = rows.row(height_of(notice));
                    draw_notice(ui, notice, row)?;
                    draw_code(ui, notice, row, copied == Some(notice.id))
                })
            })
        })
    }

    fn with(&self, id: ToastId, act: impl FnOnce(&Notifications, &Notice)) {
        if let Some(notice) = self.notices.iter().find(|notice| notice.id == id) {
            act(&self.notifications, notice);
        }
    }
}

impl View for NotificationsView {
    type Action = NoticeAction;

    fn name(&self) -> &'static str {
        "Ledge notifications"
    }

    fn size(&self) -> PanelSize {
        let foot = self.foot().map_or(0.0, |_| GAP + FOOT);
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + TOGGLE + 2.0 * GAP + self.body_height() + foot,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, NoticeAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        ui.text("Notifications", rows.row(TITLE), TextRole::BodyStrong)?;
        let quiet = Slot {
            area: rows.row(TOGGLE),
            name: "Do not disturb",
            action: NoticeAction::ToggleQuiet,
        };
        ui.toggle(quiet, self.notifications.is_quiet())?;
        let body = rows.row(self.body_height());
        match self.message() {
            Some((sentence, action)) => {
                let mut lines = Rows::new(body, GAP);
                ui.note(sentence, lines.row(FOOT), Align::Left)?;
                if let Some((name, action)) = action {
                    ui.main_button(Slot {
                        area: lines.row(FOOT),
                        name,
                        action,
                    })?;
                }
            }
            None => self.draw_list(ui, body)?,
        }
        match self.foot() {
            Some((name, action)) => {
                let area = rows.row(FOOT);
                ui.button(Slot { area, name, action })
            }
            None => Ok(()),
        }
    }

    fn act(&mut self, action: NoticeAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            NoticeAction::Open(id) => {
                self.with(id, Notifications::open);
                return Response::Close;
            }
            NoticeAction::OpenWindowsSettings => {
                self.notifications.open_windows_settings();
                return Response::Close;
            }
            NoticeAction::Dismiss(id) => self.notifications.dismiss(id),
            NoticeAction::CopyCode(id) => self.with(id, Notifications::copy_code),
            NoticeAction::ClearAll => self.notifications.clear_all(),
            NoticeAction::Undo => self.notifications.undo(),
            NoticeAction::ToggleQuiet => self.notifications.toggle_quiet(),
            NoticeAction::AskWindows => self.notifications.ask_access(),
        }
        self.notices = self.notifications.notices();
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        self.notifications.mark_seen();
        self.notices = self.notifications.notices();
        true
    }
}

/// The notices are already in the order of the apps.
fn groups(notices: &[Notice]) -> impl Iterator<Item = &[Notice]> {
    notices.chunk_by(|one, next| one.app_name == next.app_name)
}

fn height_of(notice: &Notice) -> f32 {
    ROW + notice.code.as_ref().map_or(0.0, |_| CODE_ROW)
}

fn draw_notice(ui: &mut Ui<'_, '_, NoticeAction>, notice: &Notice, area: Rect) -> Result<()> {
    let heading = notice.heading();
    let main = Rect::new(area.x, area.y, area.width - CLOSE_WIDTH, ROW);
    let slot = Slot {
        area: main,
        name: &heading,
        action: NoticeAction::Open(notice.id),
    };
    ui.choice(slot, false);
    if notice.code.is_some() {
        ui.canvas
            .spoken_as(&heading, main, || draw_message(ui, notice, main))?;
    } else {
        draw_message(ui, notice, main)?;
    }
    let close = Slot {
        area: Rect::new(main.right(), area.y, CLOSE_WIDTH, CLOSE_WIDTH),
        name: &format!("Dismiss {heading}"),
        action: NoticeAction::Dismiss(notice.id),
    };
    ui.icon_button(close, CLOSE_ICON)?;
    let hour = Rect::new(main.right(), area.y + CLOSE_WIDTH, CLOSE_WIDTH, LINE);
    ui.note(&notice.hour(), hour, Align::Center)
}

fn draw_message(ui: &Ui<'_, '_, NoticeAction>, notice: &Notice, area: Rect) -> Result<()> {
    let width = area.width - 2.0 * INSET;
    let title = Rect::new(area.x + INSET, area.y + INSET, width, LINE);
    ui.text(&notice.title, title, TextRole::Strong)?;
    let body = Rect::new(title.x, title.bottom(), width, ROW - LINE - 1.5 * INSET);
    ui.canvas
        .clipped(body, |_| ui.paragraph(&notice.body, body))
}

fn draw_code(
    ui: &mut Ui<'_, '_, NoticeAction>,
    notice: &Notice,
    area: Rect,
    is_copied: bool,
) -> Result<()> {
    let Some(code) = &notice.code else {
        return Ok(());
    };
    let digits = Rect::new(
        area.x + INSET,
        area.y + ROW,
        area.width - COPY_WIDTH - 2.0 * INSET,
        CODE_ROW,
    );
    let style = TextStyle {
        size: CODE_SIZE,
        ..TextRole::Title.style(ui.theme.text, Align::Left)
    };
    let line = ui.canvas.text_map(code.as_str(), digits, &style)?;
    ui.canvas.draw_map(&line, style.color);
    ui.button(Slot {
        area: Rect::new(area.right() - COPY_WIDTH, digits.y + GAP, COPY_WIDTH, FOOT),
        name: if is_copied { "Copied" } else { "Copy code" },
        action: NoticeAction::CopyCode(notice.id),
    })
}
