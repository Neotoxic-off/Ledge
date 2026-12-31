//! The reading pane: one message as plain text.

use ledge_core::text::{WebLink, find_links};
use ledge_net::imap::{Completeness, Mail as Message, ReadState};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Mail, inbox::MailKey, list::sender, view::MailAction};
use crate::ui::{Document, Rows, Scroll, Slot, TextRole, Ui};

const TITLE: f32 = 28.0;
const LINE: f32 = 20.0;
const BUTTON: f32 = 36.0;
const LINK: f32 = 32.0;
const GAP: f32 = 8.0;
const WAITING: f32 = 40.0;
const MAX_LINKS: usize = 3;

/// The text laid out once per message.
pub struct ReadingPane {
    key: MailKey,
    document: Document,
    links: Vec<WebLink>,
    pub scroll: Scroll,
}

impl ReadingPane {
    /// `None` while the message is on its way.
    pub fn new(mail: &Mail) -> Option<Self> {
        let state = mail.state.borrow();
        let reading = state.reading.as_ref()?;
        let message = reading.content.as_ref()?.as_ref().ok()?;
        let mut links = find_links(message.text.as_str());
        links.truncate(MAX_LINKS);
        Some(Self {
            key: reading.key.clone(),
            document: Document::new(message.text.as_str()),
            links,
            scroll: Scroll::default(),
        })
    }

    pub fn shows(&self, key: &MailKey) -> bool {
        self.key == *key
    }

    pub fn link(&self, index: usize) -> Option<&WebLink> {
        self.links.get(index)
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, MailAction>,
        area: Rect,
        message: &Message,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let summary = &message.summary;
        ui.text(summary.subject.as_str(), rows.row(TITLE), TextRole::Title)?;
        let from = format!("{} ({})", sender(summary), summary.sender_address);
        ui.note(&from, rows.row(LINE), Align::Left)?;
        draw_buttons(ui, rows.row(BUTTON), summary.state)?;
        if message.completeness == Completeness::Truncated {
            let note = "This message is long: only its beginning is shown.";
            ui.note(note, rows.row(LINE), Align::Left)?;
        }
        let rest = rows.rest();
        let links: f32 = self.links.iter().map(|_| LINK).sum();
        let text = Rect::new(rest.x, rest.y, rest.width, rest.height - links - GAP);
        let height = self.document.fit(ui.canvas, text.width - GAP)?;
        let document = &self.document;
        ui.scrolled(text, height, &mut self.scroll, |ui, content| {
            document.draw(ui, content, text)
        })?;
        let below = Rect::new(rest.x, text.bottom() + GAP, rest.width, links);
        self.draw_links(ui, below)
    }

    /// The whole address is shown, because the text of a mail can lie about it.
    fn draw_links(&self, ui: &mut Ui<'_, '_, MailAction>, area: Rect) -> Result<()> {
        let mut rows = Rows::new(area, 0.0);
        for (index, link) in self.links.iter().enumerate() {
            let row = rows.row(LINK);
            ui.region(Slot {
                area: row,
                name: &format!("Open {}", link.as_str()),
                action: MailAction::OpenLink(index),
            });
            ui.note(&format!("Open {}", link.as_str()), row, Align::Left)?;
        }
        Ok(())
    }
}

/// Shown while there is no text: `None` means that the message is on its way.
pub fn draw_waiting(
    ui: &mut Ui<'_, '_, MailAction>,
    area: Rect,
    trouble: Option<&'static str>,
) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    let text = trouble.unwrap_or("Opening the message.");
    ui.paragraph(text, rows.row(WAITING))?;
    ui.button(Slot {
        area: rows.row(BUTTON),
        name: "Close",
        action: MailAction::CloseMessage,
    })
}

fn draw_buttons(ui: &mut Ui<'_, '_, MailAction>, row: Rect, state: ReadState) -> Result<()> {
    let width = (row.width - 2.0 * GAP) / 3.0;
    let place = |left| Rect::new(left, row.y, width, row.height);
    let (first, second) = (place(row.x), place(row.x + width + GAP));
    match state {
        ReadState::Unread => ui.button(Slot {
            area: first,
            name: "Mark as read",
            action: MailAction::MarkRead,
        })?,
        ReadState::Read => ui.note("Read", first, Align::Center)?,
    }
    ui.danger_button(Slot {
        area: second,
        name: "Delete",
        action: MailAction::Delete,
    })?;
    ui.button(Slot {
        area: place(second.right() + GAP),
        name: "Close",
        action: MailAction::CloseMessage,
    })
}
