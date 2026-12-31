//! Reads the inboxes of the user. Ledge never sends mail.

mod account;
mod accounts_page;
mod connect_page;
mod inbox;
mod list;
mod microsoft_page;
mod reading;
mod sign_in;
mod view;
mod watcher;
mod worker;

use std::cell::{Cell, RefCell};

use ledge_core::switch::Switch;
use ledge_net::{
    Secret,
    imap::{Mail as Message, ReadState},
};
use ledge_win::{credentials, shell::Waker};

use crate::{kept::Kept, worker::Worker};
pub use account::MailSettings;
use account::{MailAccount, MailAddress};
use inbox::{Inbox, MailKey, Trouble};
use sign_in::SignIn;
pub use view::MailView;
use worker::{Request, Update};

pub const MAIL_ICON: char = '\u{E715}';

pub struct Mail {
    worker: Worker<Request, Update>,
    settings: Kept<MailSettings>,
    state: RefCell<MailState>,
    switch: Cell<Switch>,
    revision: Cell<u64>,
}

#[derive(Default)]
struct MailState {
    inboxes: Vec<Inbox>,
    reading: Option<Reading>,
    connection: Connection,
    /// Dropping it cancels it.
    sign_in: Option<SignIn>,
}

impl MailState {
    fn sign_in_waits(&self) -> bool {
        self.sign_in.is_some() && self.connection == Connection::Checking
    }
}

/// The message in the reading pane.
struct Reading {
    key: MailKey,
    /// `None` while it is on its way.
    content: Option<Result<Message, Trouble>>,
}

/// The mailbox being connected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Connection {
    #[default]
    Idle,
    Checking,
    Failed(Trouble),
    Done,
}

impl Mail {
    pub fn start(waker: Waker, settings: Kept<MailSettings>) -> Self {
        Self {
            worker: Worker::start_linked("mail", waker, worker::run),
            settings,
            state: RefCell::default(),
            switch: Cell::new(Switch::Off),
            revision: Cell::new(0),
        }
    }

    /// Applies the setting, when it changed.
    pub fn follow(&self, switch: Switch) {
        if self.switch.replace(switch) != switch {
            self.configure();
        }
    }

    pub fn poll(&self) {
        for update in self.worker.updates() {
            self.revision.set(self.revision.get() + 1);
            match update {
                Update::Inbox(inbox) => self.take_inbox(inbox),
                Update::Opened(key, content) => self.take_message(&key, content),
                Update::Prompt(prompt) => {
                    if let Some(sign_in) = &mut self.state.borrow_mut().sign_in {
                        sign_in.prompt = Some(prompt);
                    }
                }
                Update::Connected(Ok(account)) => self.add(account),
                Update::Connected(Err(trouble)) => {
                    self.state.borrow_mut().connection = Connection::Failed(trouble);
                }
            }
        }
    }

    /// Among the latest messages of each mailbox.
    pub fn unread(&self) -> usize {
        self.state.borrow().inboxes.iter().map(Inbox::unread).sum()
    }

    fn take_inbox(&self, latest: Inbox) {
        // A mailbox can be removed while its answer is on its way.
        let is_known = |account: &MailAccount| account.address == latest.address;
        if !self.switch.get().is_on() || !self.settings.get().accounts.iter().any(is_known) {
            return;
        }
        let inboxes = &mut self.state.borrow_mut().inboxes;
        match inboxes
            .iter_mut()
            .find(|known| known.address == latest.address)
        {
            Some(known) => *known = latest,
            None => inboxes.push(latest),
        }
    }

    fn take_message(&self, key: &MailKey, content: Result<Message, Trouble>) {
        if let Some(reading) = &mut self.state.borrow_mut().reading
            && reading.key == *key
        {
            reading.content = Some(content);
        }
    }

    fn open(&self, key: MailKey) {
        self.state.borrow_mut().reading = Some(Reading {
            key: key.clone(),
            content: None,
        });
        self.worker.request(Request::Read(key));
    }

    fn close(&self) {
        self.state.borrow_mut().reading = None;
    }

    fn mark_read(&self, key: MailKey) {
        self.change_inbox(&key, |inbox| inbox.mark_read(key.id));
        if let Some(reading) = &mut self.state.borrow_mut().reading
            && let Some(Ok(message)) = &mut reading.content
        {
            message.summary.state = ReadState::Read;
        }
        self.worker.request(Request::MarkRead(key));
    }

    fn delete(&self, key: MailKey) {
        self.change_inbox(&key, |inbox| inbox.remove(key.id));
        self.close();
        self.worker.request(Request::Delete(key));
    }

    fn change_inbox(&self, key: &MailKey, change: impl FnOnce(&mut Inbox)) {
        let inboxes = &mut self.state.borrow_mut().inboxes;
        if let Some(inbox) = inboxes
            .iter_mut()
            .find(|known| known.address == key.address)
        {
            change(inbox);
        }
    }

    fn reload(&self) {
        self.worker.request(Request::ReloadAll);
    }

    fn connect(&self, account: MailAccount, password: Secret) {
        self.set_connection(Connection::Checking);
        self.worker.request(Request::Connect(account, password));
    }

    /// Cancels the Microsoft sign-in that waits, if any.
    fn set_connection(&self, connection: Connection) {
        let mut state = self.state.borrow_mut();
        state.connection = connection;
        state.sign_in = None;
    }

    /// The password or the token works and is already kept.
    fn add(&self, account: MailAccount) {
        self.set_connection(Connection::Done);
        self.settings.change(|settings| {
            settings
                .accounts
                .retain(|known| known.address != account.address);
            settings.accounts.push(account);
        });
        self.configure();
    }

    fn remove(&self, address: &MailAddress) {
        if let Err(error) = credentials::delete(&address.credential()) {
            eprintln!("ledge: cannot delete the password: {error}");
        }
        self.settings
            .change(|settings| settings.accounts.retain(|known| known.address != *address));
        self.close();
        self.configure();
    }

    fn open_link(&self, link: String) {
        self.worker.request(Request::OpenLink(link));
    }

    fn configure(&self) {
        let accounts = if self.switch.get().is_on() {
            self.settings.get().accounts.clone()
        } else {
            Vec::new()
        };
        let is_followed = |inbox: &Inbox| {
            let mut addresses = accounts.iter().map(|account| &account.address);
            addresses.any(|address| *address == inbox.address)
        };
        self.state.borrow_mut().inboxes.retain(is_followed);
        self.worker.request(Request::Configure(accounts));
    }
}
