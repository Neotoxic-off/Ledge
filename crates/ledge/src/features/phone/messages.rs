//! The text messages of a phone: the threads, then one of them.

use ledge_phone::{Direction, PhoneRequest, ReadState, TextMessage, ThreadId};
use ledge_win::{
    Result,
    canvas::{Align, Flow, Rect, TextStyle},
};

use super::{device::Device, notifications::one_line, view::PhoneAction};
use crate::{
    features::date::short_date,
    ui::{Gesture, Rows, Scroll, Slot, TextField, TextRole, Ui},
};

const THREAD: f32 = 56.0;
const HEADER: f32 = 36.0;
const FIELD: f32 = 40.0;
const GAP: f32 = 8.0;
const DATE: f32 = 64.0;
const SEND: f32 = 80.0;
const BACK: f32 = 80.0;
const EMPTY: f32 = 60.0;
const BUBBLE_PADDING: f32 = 10.0;
/// How much of the width a message may take.
const BUBBLE_PART: f32 = 0.78;
const MILLISECONDS: i64 = 1000;
/// Only what fits in a few screens is laid out.
const SHOWN_MESSAGES: usize = 50;

#[derive(Default)]
pub struct MessageList {
    pub scroll: Scroll,
    pub open: Option<ThreadId>,
    answer: TextField,
}

impl MessageList {
    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, PhoneAction>,
        area: Rect,
        device: &Device,
    ) -> Result<()> {
        match self.open {
            Some(thread) => self.draw_thread(ui, area, device, thread),
            None => self.draw_threads(ui, area, &device.threads()),
        }
    }

    fn draw_threads(
        &mut self,
        ui: &mut Ui<'_, '_, PhoneAction>,
        area: Rect,
        threads: &[&TextMessage],
    ) -> Result<()> {
        if threads.is_empty() {
            let row = Rect::new(area.x, area.y, area.width, EMPTY);
            let help = "No message yet. The KDE Connect application must be allowed to read text messages.";
            return ui.paragraph(help, row);
        }
        let height = threads.iter().map(|_| THREAD).sum();
        ui.scrolled(area, height, &mut self.scroll, |ui, content| {
            let mut rows = Rows::new(content, 0.0);
            for (index, message) in threads.iter().enumerate() {
                draw_row(ui, rows.row(THREAD), index, message)?;
            }
            Ok(())
        })
    }

    fn draw_thread(
        &mut self,
        ui: &mut Ui<'_, '_, PhoneAction>,
        area: Rect,
        device: &Device,
        thread: ThreadId,
    ) -> Result<()> {
        let mut messages: Vec<&TextMessage> = device.thread(thread).collect();
        messages.drain(..messages.len().saturating_sub(SHOWN_MESSAGES));
        let header = Rect::new(area.x, area.y, area.width, HEADER);
        draw_header(ui, header, messages.last().copied())?;
        let field = Rect::new(area.x, area.bottom() - FIELD, area.width, FIELD);
        let top = header.bottom() + GAP;
        let list = Rect::new(area.x, top, area.width, field.y - GAP - top);
        let mut bubbles = Vec::with_capacity(messages.len());
        for message in messages {
            bubbles.push(Bubble::measure(ui, message, list.width)?);
        }
        let height = bubbles.iter().map(|bubble| bubble.height + GAP).sum();
        ui.scrolled(list, height, &mut self.scroll, |ui, content| {
            let mut rows = Rows::new(content, GAP);
            bubbles
                .iter()
                .try_for_each(|bubble| bubble.draw(ui, rows.row(bubble.height)))
        })?;
        let send = Rect::new(field.right() - SEND, field.y, SEND, FIELD);
        let slot = Slot {
            area: Rect::new(field.x, field.y, field.width - SEND - GAP, FIELD),
            name: "Text message",
            action: PhoneAction::EditMessage,
        };
        ui.field(slot, &mut self.answer, "Type a message")?;
        ui.main_button(Slot {
            area: send,
            name: "Send",
            action: PhoneAction::SendMessage,
        })
    }

    pub fn show(&mut self, thread: Option<ThreadId>) {
        self.open = thread;
        self.scroll = Scroll::default();
        self.answer.clear();
    }

    pub fn edit(&mut self, gesture: Gesture) -> bool {
        self.answer.apply(gesture)
    }

    /// The message to send to everybody in the thread, once.
    pub fn take_answer(&mut self, device: &Device) -> Option<PhoneRequest> {
        let body = self.answer.text().trim().to_owned();
        let last = device.thread(self.open?).last()?;
        if body.is_empty() {
            return None;
        }
        self.answer.clear();
        Some(PhoneRequest::SendTextMessage {
            recipients: last.contacts.clone(),
            body,
            sim: last.sim,
        })
    }
}

/// A message with its height, measured before the list is placed.
struct Bubble<'a> {
    message: &'a TextMessage,
    text: String,
    width: f32,
    height: f32,
}

impl<'a> Bubble<'a> {
    fn measure(
        ui: &Ui<'_, '_, PhoneAction>,
        message: &'a TextMessage,
        available: f32,
    ) -> Result<Self> {
        let text = shown_text(message);
        let limit = available * BUBBLE_PART - 2.0 * BUBBLE_PADDING;
        let size = ui.canvas.measure(&text, &body_style(ui), limit)?;
        Ok(Self {
            message,
            text,
            width: size.width.min(limit) + 2.0 * BUBBLE_PADDING,
            height: size.height + 2.0 * BUBBLE_PADDING,
        })
    }

    /// Sent messages are on the right with an outline, received ones on the left with a ground.
    fn draw(&self, ui: &Ui<'_, '_, PhoneAction>, row: Rect) -> Result<()> {
        let radius = ui.theme.control_radius;
        let place = |left| Rect::new(left, row.y, self.width, row.height);
        let area = match self.message.direction {
            Direction::Received => {
                let area = place(row.x);
                ui.canvas.fill(area, radius, ui.theme.raised);
                area
            }
            Direction::Sent => {
                let area = place(row.right() - self.width - GAP);
                ui.canvas.stroke(area, radius, 1.0, ui.theme.edge);
                area
            }
        };
        ui.canvas
            .text(&self.text, area.inset(BUBBLE_PADDING), &body_style(ui))
    }
}

fn body_style(ui: &Ui<'_, '_, PhoneAction>) -> TextStyle {
    TextStyle {
        flow: Flow::Paragraph,
        ..TextRole::Label.style(ui.theme.text, Align::Left)
    }
}

fn shown_text(message: &TextMessage) -> String {
    match (message.body.as_str(), message.attachment_count) {
        ("", 0) => "Empty message".to_owned(),
        ("", _) => "Attachment, on the phone".to_owned(),
        (body, 0) => body.to_owned(),
        (body, _) => format!("{body}\n(with an attachment, on the phone)"),
    }
}

fn contacts(message: &TextMessage) -> String {
    let names: Vec<&str> = message.contacts.iter().map(|who| who.0.as_str()).collect();
    names.join(", ")
}

fn draw_row(
    ui: &mut Ui<'_, '_, PhoneAction>,
    row: Rect,
    index: usize,
    message: &TextMessage,
) -> Result<()> {
    let who = contacts(message);
    let title = match message.state {
        ReadState::Unread => format!("{who} (unread)"),
        ReadState::Read => who,
    };
    ui.region(Slot {
        area: row,
        name: &format!("Conversation with {title}"),
        action: PhoneAction::OpenThread(index),
    });
    let texts = Rect::new(row.x + GAP, row.y, row.width - DATE - 3.0 * GAP, row.height);
    ui.two_lines(&title, &one_line(&shown_text(message)), texts)?;
    let date = Rect::new(texts.right(), row.y, DATE, row.height);
    let sent = short_date(Some(message.date.0 / MILLISECONDS));
    ui.note(&sent, date, Align::Right)
}

fn draw_header(
    ui: &mut Ui<'_, '_, PhoneAction>,
    row: Rect,
    last: Option<&TextMessage>,
) -> Result<()> {
    let back = Rect::new(row.x, row.y, BACK, row.height);
    ui.button(Slot {
        area: back,
        name: "Back",
        action: PhoneAction::CloseThread,
    })?;
    let left = back.right() + GAP;
    let title = Rect::new(left, row.y, row.right() - left, row.height);
    let who = last.map(contacts).unwrap_or_default();
    ui.text(&who, title, TextRole::Strong)
}
