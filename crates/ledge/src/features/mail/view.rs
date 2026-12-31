//! The mail panel: the list, the reading pane and the mailboxes.

use std::rc::Rc;

use ledge_win::{
    Result,
    canvas::Rect,
    surface::{Key, KeyPress},
};

use super::{
    Connection, Mail,
    account::MailAddress,
    accounts_page::{self, connect_slot, draw_troubles},
    connect_page::ConnectPage,
    inbox::Filter,
    list::MailList,
    reading::{ReadingPane, draw_waiting},
    sign_in::MicrosoftLink,
};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const LIST_WIDTH: f32 = 440.0;
const WIDE: f32 = 920.0;
const HEIGHT: f32 = 600.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TITLE: f32 = 28.0;
const ICON: f32 = 36.0;
const BUTTON: f32 = 40.0;
const TEXT: f32 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailAction {
    Open(usize),
    CloseMessage,
    MarkRead,
    Delete,
    OpenLink(usize),
    Filter(Filter),
    NextAccount,
    Reload,
    ShowInbox,
    ShowAccounts,
    RemoveAccount(usize),
    ShowConnect,
    /// The mailbox of this inbox lost its access.
    SignInAgain(usize),
    EditAddress,
    EditHost,
    EditPassword,
    EditApplication,
    OpenPasswordPage,
    OpenMicrosoft(MicrosoftLink),
    Continue,
}

enum Page {
    Inbox,
    Accounts,
    Connect(Box<ConnectPage>),
}

pub struct MailView {
    mail: Rc<Mail>,
    page: Page,
    list: MailList,
    pane: Option<ReadingPane>,
    seen: u64,
}

impl MailView {
    pub fn new(mail: Rc<Mail>) -> Self {
        let waiting = mail.state.borrow();
        let address = waiting
            .sign_in
            .as_ref()
            .map(|begun| begun.account.address.clone());
        drop(waiting);
        // The browser closed the panel while the user signs in.
        let page = address.map_or(Page::Inbox, |address| microsoft_page(address, &mail));
        Self {
            page,
            list: MailList::new(&mail),
            pane: ReadingPane::new(&mail),
            seen: mail.revision.get(),
            mail,
        }
    }

    fn is_reading(&self) -> bool {
        matches!(self.page, Page::Inbox) && self.mail.state.borrow().reading.is_some()
    }

    fn draw_inbox(&mut self, ui: &mut Ui<'_, '_, MailAction>, area: Rect) -> Result<()> {
        let left = Rect::new(area.x, area.y, LIST_WIDTH - 2.0 * PADDING, area.height);
        let mut rows = Rows::new(left, GAP);
        draw_header(ui, rows.row(TITLE))?;
        if self.mail.settings.get().accounts.is_empty() {
            ui.paragraph("No mailbox is connected.", rows.row(TEXT))?;
            return ui.main_button(connect_slot(rows.row(BUTTON)));
        }
        let state = self.mail.state.borrow();
        draw_troubles(ui, &mut rows, &state.inboxes)?;
        let reading = state.reading.as_ref();
        self.list
            .draw(ui, rows.rest(), reading.map(|reading| &reading.key))?;
        let Some(reading) = reading else {
            return Ok(());
        };
        let x = left.right() + 2.0 * PADDING;
        let right = Rect::new(x, area.y, area.right() - x, area.height);
        match (&reading.content, &mut self.pane) {
            (Some(Ok(message)), Some(pane)) => pane.draw(ui, right, message),
            (Some(Err(trouble)), _) => draw_waiting(ui, right, Some(trouble.sentence())),
            _ => draw_waiting(ui, right, None),
        }
    }

    /// The message that is open, for the buttons of the reading pane.
    fn act_on_message(&self, action: MailAction) {
        let state = self.mail.state.borrow();
        let Some(key) = state.reading.as_ref().map(|reading| reading.key.clone()) else {
            return;
        };
        drop(state);
        match action {
            MailAction::MarkRead => self.mail.mark_read(key),
            MailAction::Delete => self.mail.delete(key),
            _ => self.mail.close(),
        }
    }

    fn open_link(&self, action: MailAction) {
        let link = match (action, &self.page) {
            (MailAction::OpenLink(index), _) => {
                let link = self.pane.as_ref().and_then(|pane| pane.link(index));
                link.map(|link| link.as_str().to_owned())
            }
            (_, Page::Connect(page)) => page.password_page().map(str::to_owned),
            _ => None,
        };
        if let Some(link) = link {
            self.mail.open_link(link);
        }
    }

    fn remove_account(&self, index: usize) {
        let settings = self.mail.settings.get();
        let address = settings
            .accounts
            .get(index)
            .map(|known| known.address.clone());
        drop(settings);
        if let Some(address) = address {
            self.mail.remove(&address);
        }
    }

    fn sign_in_again(&mut self, index: usize) {
        let state = self.mail.state.borrow();
        let address = state.inboxes.get(index).map(|inbox| inbox.address.clone());
        drop(state);
        if let Some(address) = address {
            self.show(microsoft_page(address, &self.mail));
        }
    }

    fn show(&mut self, page: Page) {
        self.mail.set_connection(Connection::Idle);
        self.page = page;
    }

    fn edit(&mut self, action: MailAction, gesture: Gesture) -> Response {
        if let Page::Connect(page) = &mut self.page
            && page.edit(action, gesture)
        {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn advance(&mut self) {
        if let Page::Connect(page) = &mut self.page {
            page.advance(&self.mail);
        }
    }

    /// Takes the latest state of the feature.
    fn update(&mut self) {
        self.list.refresh(&self.mail);
        if self.mail.state.borrow().connection == Connection::Done {
            self.show(Page::Inbox);
        }
        let state = self.mail.state.borrow();
        let is_shown = match (&state.reading, &self.pane) {
            (Some(reading), Some(pane)) => pane.shows(&reading.key),
            _ => false,
        };
        drop(state);
        if !is_shown {
            self.pane = ReadingPane::new(&self.mail);
        }
    }
}

impl View for MailView {
    type Action = MailAction;

    fn name(&self) -> &'static str {
        "Ledge mail"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: if self.is_reading() { WIDE } else { LIST_WIDTH },
            height: HEIGHT,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, MailAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        match &mut self.page {
            Page::Inbox => self.draw_inbox(ui, area),
            Page::Accounts => accounts_page::draw(ui, area, &self.mail),
            Page::Connect(page) => page.draw(ui, area, &self.mail.state.borrow()),
        }
    }

    fn act(&mut self, action: MailAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return self.edit(action, gesture);
        }
        match action {
            MailAction::Open(index) => {
                if let Some(key) = self.list.key(index) {
                    self.mail.open(key);
                }
            }
            MailAction::CloseMessage | MailAction::MarkRead | MailAction::Delete => {
                self.act_on_message(action);
            }
            MailAction::OpenLink(_) | MailAction::OpenPasswordPage => self.open_link(action),
            MailAction::OpenMicrosoft(link) => self.mail.open_microsoft(link),
            MailAction::Filter(filter) => self.list.filter = filter,
            MailAction::NextAccount => self.list.show_next_account(&self.mail),
            MailAction::Reload => self.mail.reload(),
            MailAction::ShowInbox => self.show(Page::Inbox),
            MailAction::ShowAccounts => self.show(Page::Accounts),
            MailAction::RemoveAccount(index) => self.remove_account(index),
            MailAction::ShowConnect => self.show(Page::Connect(Box::new(ConnectPage::new()))),
            MailAction::SignInAgain(index) => self.sign_in_again(index),
            MailAction::Continue => self.advance(),
            MailAction::EditAddress
            | MailAction::EditHost
            | MailAction::EditPassword
            | MailAction::EditApplication => {}
        }
        self.update();
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match (press.key, &self.page) {
            (Key::Enter, Page::Connect(_)) => self.advance(),
            (Key::Escape, Page::Connect(_) | Page::Accounts) => self.show(Page::Inbox),
            (Key::Escape, Page::Inbox) if self.is_reading() => self.mail.close(),
            _ => return Response::Ignored,
        }
        self.update();
        Response::Redraw
    }

    fn scroll(&mut self, point: Point, steps: f32) -> Response {
        let scroll: Option<&mut Scroll> = if point.x > LIST_WIDTH {
            self.pane.as_mut().map(|pane| &mut pane.scroll)
        } else {
            Some(&mut self.list.scroll)
        };
        if scroll.is_some_and(|scroll| scroll.turn(steps)) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.mail.revision.get();
        let has_changed = std::mem::replace(&mut self.seen, latest) != latest;
        if has_changed {
            self.update();
        }
        has_changed
    }
}

fn microsoft_page(address: MailAddress, mail: &Mail) -> Page {
    Page::Connect(Box::new(ConnectPage::microsoft(address, mail)))
}

fn draw_header(ui: &mut Ui<'_, '_, MailAction>, row: Rect) -> Result<()> {
    ui.text("Mail", row, TextRole::BodyStrong)?;
    let accounts = Rect::new(row.right() - ICON, row.y, ICON, row.height);
    let reload = Rect::new(accounts.x - ICON - GAP, row.y, ICON, row.height);
    let slot = |area, name, action| Slot { area, name, action };
    ui.icon_button(
        slot(reload, "Look for new mail", MailAction::Reload),
        '\u{E72C}',
    )?;
    ui.icon_button(
        slot(accounts, "Mailboxes", MailAction::ShowAccounts),
        '\u{E713}',
    )
}
