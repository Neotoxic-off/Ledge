//! The list of messages.

use ledge_net::imap::{MailSummary, ReadState};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    account::MailAddress,
    inbox::{Filter, MailKey, select},
    view::MailAction,
};
use crate::{
    features::{date::short_date, mail::Mail},
    ui::{Rows, Scroll, Slot, Ui},
};

const ROW: f32 = 60.0;
const DATE: f32 = 64.0;
const MARK: f32 = 8.0;
const INSET: f32 = 14.0;
const GAP: f32 = 8.0;
const FILTERS: f32 = 32.0;
const EMPTY: f32 = 40.0;

/// What is shown, so that a click finds the message it was made on.
pub struct MailList {
    pub filter: Filter,
    /// `None` for every mailbox.
    pub account: Option<MailAddress>,
    messages: Vec<(MailKey, MailSummary)>,
    pub scroll: Scroll,
}

impl MailList {
    pub fn new(mail: &Mail) -> Self {
        let mut list = Self {
            filter: Filter::All,
            account: None,
            messages: Vec::new(),
            scroll: Scroll::default(),
        };
        list.refresh(mail);
        list
    }

    pub fn refresh(&mut self, mail: &Mail) {
        let state = mail.state.borrow();
        let is_followed =
            |address: &MailAddress| state.inboxes.iter().any(|inbox| inbox.address == *address);
        self.account = self.account.take().filter(is_followed);
        self.messages = select(&state.inboxes, self.filter, self.account.as_ref());
    }

    pub fn key(&self, index: usize) -> Option<MailKey> {
        self.messages.get(index).map(|(key, _)| key.clone())
    }

    /// The next mailbox, then all of them again.
    pub fn show_next_account(&mut self, mail: &Mail) {
        let settings = mail.settings.get();
        let mut addresses = settings.accounts.iter().map(|account| &account.address);
        let next = match &self.account {
            Some(current) => addresses.skip_while(|address| *address != current).nth(1),
            None => addresses.next(),
        };
        self.account = next.cloned();
        self.refresh(mail);
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, MailAction>,
        area: Rect,
        open: Option<&MailKey>,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        self.draw_filters(ui, rows.row(FILTERS))?;
        if self.messages.is_empty() {
            let help = match self.filter {
                Filter::All => "No message to show.",
                Filter::Unread => "Everything is read.",
            };
            return ui.paragraph(help, rows.row(EMPTY));
        }
        let height = std::iter::repeat_n(ROW, self.messages.len()).sum();
        let list = rows.rest();
        let messages = &self.messages;
        ui.scrolled(list, height, &mut self.scroll, |ui, content| {
            let mut places = Rows::new(content, 0.0);
            for (index, (key, message)) in messages.iter().enumerate() {
                let slot = Slot {
                    area: places.row(ROW),
                    name: &spoken(message),
                    action: MailAction::Open(index),
                };
                draw_message(ui, slot, message, (list, open == Some(key)))?;
            }
            Ok(())
        })
    }

    fn draw_filters(&self, ui: &mut Ui<'_, '_, MailAction>, row: Rect) -> Result<()> {
        let width = (row.width - GAP) / 4.0;
        let all = Rect::new(row.x, row.y, width, row.height);
        let unread = Rect::new(all.right(), row.y, width, row.height);
        let account = Rect::new(unread.right() + GAP, row.y, 2.0 * width, row.height);
        for (area, name, filter) in [
            (all, "All", Filter::All),
            (unread, "Unread", Filter::Unread),
        ] {
            let action = MailAction::Filter(filter);
            ui.segment(Slot { area, name, action }, self.filter == filter)?;
        }
        let name = self
            .account
            .as_ref()
            .map_or("Every mailbox", MailAddress::as_str);
        ui.button(Slot {
            area: account,
            name,
            action: MailAction::NextAccount,
        })
    }
}

/// `visible` is the place of the list: a row out of it is recorded but not drawn.
fn draw_message(
    ui: &mut Ui<'_, '_, MailAction>,
    slot: Slot<'_, MailAction>,
    message: &MailSummary,
    (visible, is_open): (Rect, bool),
) -> Result<()> {
    let area = slot.area;
    if area.bottom() < visible.y || area.y > visible.bottom() {
        ui.record_choice(slot, is_open);
        return Ok(());
    }
    if is_open {
        ui.choice(slot, true);
    } else {
        ui.region(slot);
    }
    if message.state == ReadState::Unread {
        let top = area.y + (area.height - MARK) / 2.0;
        let mark = Rect::new(area.x, top, MARK, MARK);
        ui.canvas.fill(mark, MARK / 2.0, ui.theme.accent);
    }
    let texts = Rect::new(
        area.x + INSET,
        area.y,
        area.width - INSET - DATE - GAP,
        area.height,
    );
    ui.two_lines(sender(message), message.subject.as_str(), texts)?;
    let date = Rect::new(texts.right(), area.y, DATE, area.height);
    ui.note(
        &short_date(message.date.map(|sent| sent.0)),
        date,
        Align::Right,
    )
}

pub fn sender(message: &MailSummary) -> &str {
    if message.sender_name.is_empty() {
        message.sender_address.as_str()
    } else {
        message.sender_name.as_str()
    }
}

fn spoken(message: &MailSummary) -> String {
    let state = match message.state {
        ReadState::Unread => "Unread, ",
        ReadState::Read => "",
    };
    format!("{state}{}, {}", sender(message), message.subject)
}
