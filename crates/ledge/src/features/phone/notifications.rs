//! The notifications of a phone, with their buttons.

use ledge_core::login_code;
use ledge_phone::{Notification, PhoneRequest, Removal};
use ledge_win::{Result, canvas::Rect};

use super::view::PhoneAction;
use crate::ui::{Gesture, Rows, Scroll, Slot, TextField, Ui};

const TEXTS: f32 = 56.0;
const BUTTONS: f32 = 36.0;
const GAP: f32 = 8.0;
const CLOSE: f32 = 36.0;
const SEND: f32 = 80.0;
const EMPTY: f32 = 40.0;
const CLOSE_ICON: char = '\u{E711}';
/// More would not fit in a row.
const MAX_ACTIONS: usize = 3;

/// The list, and the answer being typed.
#[derive(Default)]
pub struct NotificationList {
    pub scroll: Scroll,
    /// The notification being answered stays the same when the list moves.
    answering: Option<Notification>,
    answer: TextField,
}

impl NotificationList {
    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, PhoneAction>,
        area: Rect,
        notifications: &[Notification],
    ) -> Result<()> {
        if notifications.is_empty() {
            let row = Rect::new(area.x, area.y, area.width, EMPTY);
            return ui.paragraph("The phone has no notification.", row);
        }
        let height = notifications.iter().map(|shown| self.height(shown)).sum();
        let mut scroll = self.scroll;
        let drawn = ui.scrolled(area, height, &mut scroll, |ui, content| {
            let mut rows = Rows::new(content, 0.0);
            for (index, notification) in notifications.iter().enumerate() {
                let row = rows.row(self.height(notification));
                self.draw_notification(ui, row, index, notification)?;
            }
            Ok(())
        });
        self.scroll = scroll;
        drawn
    }

    fn is_answering(&self, notification: &Notification) -> bool {
        let open = self.answering.as_ref();
        open.is_some_and(|open| open.id == notification.id)
    }

    fn height(&self, notification: &Notification) -> f32 {
        if self.is_answering(notification) || has_buttons(notification) {
            TEXTS + BUTTONS + GAP
        } else {
            TEXTS + GAP
        }
    }

    fn draw_notification(
        &mut self,
        ui: &mut Ui<'_, '_, PhoneAction>,
        row: Rect,
        index: usize,
        notification: &Notification,
    ) -> Result<()> {
        let title = format!("{}: {}", notification.application, notification.title);
        let texts = Rect::new(row.x, row.y, row.width - CLOSE - GAP, TEXTS);
        // Long messages are shown on one line: the whole text is on the phone.
        let message = one_line(&notification.text);
        let has_code = login_code::extract(&format!("{title}\n{}", notification.text)).is_some();
        let heading = if has_code {
            format!("{}: login code", notification.application)
        } else {
            title.clone()
        };
        if has_code {
            ui.canvas
                .spoken_as(&heading, texts, || ui.two_lines(&title, &message, texts))?;
        } else {
            ui.two_lines(&title, &message, texts)?;
        }
        if notification.removal == Removal::Allowed {
            let slot = Slot {
                area: Rect::new(row.right() - CLOSE, row.y, CLOSE, CLOSE),
                name: &format!("Clear {heading}"),
                action: PhoneAction::Dismiss(index),
            };
            ui.icon_button(slot, CLOSE_ICON)?;
        }
        let below = Rect::new(row.x, texts.bottom(), row.width, BUTTONS);
        if self.is_answering(notification) {
            draw_answer(ui, below, &mut self.answer)
        } else {
            draw_actions(ui, below, index, notification)
        }
    }

    pub fn start_answer(&mut self, notification: Option<&Notification>) {
        self.answering = notification.cloned();
        self.answer.clear();
    }

    pub fn edit(&mut self, gesture: Gesture) -> bool {
        self.answer.apply(gesture)
    }

    /// The answer to send, once.
    pub fn take_answer(&mut self) -> Option<PhoneRequest> {
        let message = self.answer.text().trim().to_owned();
        if message.is_empty() {
            return None;
        }
        let reply_id = self.answering.take()?.reply_id?;
        self.answer.clear();
        Some(PhoneRequest::ReplyToNotification { reply_id, message })
    }
}

fn has_buttons(notification: &Notification) -> bool {
    notification.reply_id.is_some() || !notification.actions.is_empty()
}

fn draw_answer(ui: &mut Ui<'_, '_, PhoneAction>, row: Rect, answer: &mut TextField) -> Result<()> {
    let field = Slot {
        area: Rect::new(row.x, row.y, row.width - SEND - GAP, row.height),
        name: "Reply",
        action: PhoneAction::EditReply,
    };
    let send = Rect::new(row.right() - SEND, row.y, SEND, row.height);
    ui.field(field, answer, "Type a reply")?;
    ui.button(Slot {
        area: send,
        name: "Send",
        action: PhoneAction::SendReply,
    })
}

/// The buttons that the application of the phone gives, such as "Mark as read".
fn draw_actions(
    ui: &mut Ui<'_, '_, PhoneAction>,
    row: Rect,
    index: usize,
    notification: &Notification,
) -> Result<()> {
    let reply = notification
        .reply_id
        .iter()
        .map(|_| ("Reply", PhoneAction::StartReply(index)));
    let actions = notification.actions.iter().enumerate();
    let actions = actions.map(|(action, title)| {
        let action = PhoneAction::RunAction {
            notification: index,
            action,
        };
        (title.as_str(), action)
    });
    let buttons: Vec<(&str, PhoneAction)> = reply.chain(actions).take(MAX_ACTIONS).collect();
    if buttons.is_empty() {
        return Ok(());
    }
    ui.buttons(row, &buttons)
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_with_line_breaks_fits_in_one_line() {
        assert_eq!(one_line(" a\n\nb \t c "), "a b c");
    }
}
