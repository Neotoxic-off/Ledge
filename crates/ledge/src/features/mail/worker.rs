//! Lists, opens and changes the messages.

use std::sync::mpsc::{Receiver, Sender};

use ledge_net::{
    Secret,
    imap::{Account, Mail, MailSummary, Mailbox, MessageCount, PageRequest},
    microsoft::Prompt,
};
use ledge_win::{
    apps::{LaunchTarget, launch},
    credentials::{self, Credential},
};

use super::{
    account::{MailAccount, MailAddress},
    inbox::{Inbox, MailKey, Trouble},
    sign_in,
    watcher::Watcher,
};
use crate::worker::{Reporter, Wake, wait};

const LATEST: PageRequest = PageRequest {
    skip: MessageCount(0),
    count: MessageCount(50),
};

pub enum Request {
    /// The mailboxes to follow; none when the user turned the mail off.
    Configure(Vec<MailAccount>),
    /// Tries the password or the refresh token, and keeps it when it works.
    Connect(MailAccount, Secret),
    /// Gets a refresh token from Microsoft, until the channel closes.
    SignIn(MailAccount, Receiver<()>),
    Reload(MailAddress),
    /// Reloads on a new connection.
    Reopen(MailAddress),
    ReloadAll,
    Read(MailKey),
    MarkRead(MailKey),
    Delete(MailKey),
    OpenLink(String),
}

pub enum Update {
    Inbox(Inbox),
    Opened(MailKey, Result<Mail, Trouble>),
    Connected(Result<MailAccount, Trouble>),
    /// The code that Microsoft waits for.
    Prompt(Prompt),
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<Update>, own: Sender<Request>) {
    let mut office = Office {
        boxes: Vec::new(),
        own,
        reporter,
    };
    while let Wake::Request(request) = wait(requests, None) {
        if !office.handle(request) {
            return;
        }
    }
}

// shortcut: one thread asks every server in turn, give each its own when a slow one is felt.
struct Office<'a> {
    boxes: Vec<PostBox>,
    own: Sender<Request>,
    reporter: &'a Reporter<Update>,
}

struct PostBox {
    account: MailAccount,
    /// Shared with the watcher, so that both use the same tokens.
    login: Result<Account, Trouble>,
    /// Opened when it is first needed.
    connection: Option<Mailbox>,
    /// Asking again with a refused password could lock the account.
    refusal: Option<Trouble>,
    messages: Vec<MailSummary>,
    _watcher: Option<Watcher>,
}

impl Office<'_> {
    /// Returns false when nobody listens any more, like the methods below.
    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Configure(accounts) => self.configure(accounts),
            Request::Connect(account, secret) => {
                let checked = connect(&account, secret);
                if checked.is_ok() {
                    // The old connection may hold a refused password.
                    self.boxes
                        .retain(|known| known.account.address != account.address);
                }
                self.reporter
                    .report(Update::Connected(checked.map(|()| account)))
            }
            Request::SignIn(account, stop) => self.sign_in(account, stop),
            Request::Reload(address) => self.reload(&address),
            Request::Reopen(address) => {
                if let Some(post_box) = self.find(&address) {
                    post_box.connection = None;
                }
                self.reload(&address)
            }
            Request::ReloadAll => {
                let addresses: Vec<MailAddress> = self.addresses().cloned().collect();
                addresses.iter().all(|address| self.reload(address))
            }
            Request::Read(key) => {
                let mail = self.ask(&key.address, |mailbox| mailbox.read(key.id));
                self.reporter.report(Update::Opened(key, mail))
            }
            Request::MarkRead(key) => self.change(&key, |mailbox| mailbox.mark_read(key.id)),
            Request::Delete(key) => self.change(&key, |mailbox| mailbox.delete(key.id)),
            Request::OpenLink(link) => {
                if let Err(error) = launch(LaunchTarget::Link(&link)) {
                    eprintln!("ledge: cannot open the link: {error}");
                }
                true
            }
        }
    }

    fn configure(&mut self, accounts: Vec<MailAccount>) -> bool {
        self.boxes.retain(|kept| accounts.contains(&kept.account));
        let mut is_heard = true;
        for account in accounts {
            if self.addresses().any(|known| *known == account.address) {
                continue;
            }
            let address = account.address.clone();
            self.boxes.push(PostBox::new(account, &self.own));
            is_heard &= self.reload(&address);
        }
        is_heard
    }

    fn sign_in(&self, account: MailAccount, stop: Receiver<()>) -> bool {
        match sign_in::start(account, stop, self.own.clone(), self.reporter.clone()) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("ledge: cannot sign in: {error}");
                let trouble = Trouble::Unreachable;
                self.reporter.report(Update::Connected(Err(trouble)))
            }
        }
    }

    fn find(&mut self, address: &MailAddress) -> Option<&mut PostBox> {
        self.boxes
            .iter_mut()
            .find(|post| post.account.address == *address)
    }

    fn addresses(&self) -> impl Iterator<Item = &MailAddress> {
        self.boxes.iter().map(|known| &known.account.address)
    }

    /// The interface already shows the change; the list tells when it did not work.
    fn change(
        &mut self,
        key: &MailKey,
        action: impl FnOnce(&mut Mailbox) -> ledge_net::Result<()>,
    ) -> bool {
        match self.ask(&key.address, action) {
            Ok(()) => true,
            Err(_) => self.reload(&key.address),
        }
    }

    fn reload(&mut self, address: &MailAddress) -> bool {
        let latest = self.ask(address, |mailbox| mailbox.list(LATEST));
        // Not `find`, which would also borrow the reporter.
        let mut boxes = self.boxes.iter_mut();
        let Some(post_box) = boxes.find(|post| post.account.address == *address) else {
            return true;
        };
        let trouble = match latest {
            Ok(page) => {
                post_box.messages = page.messages;
                None
            }
            Err(trouble) => Some(trouble),
        };
        self.reporter.report(Update::Inbox(Inbox {
            address: address.clone(),
            messages: post_box.messages.clone(),
            trouble,
        }))
    }

    fn ask<T>(
        &mut self,
        address: &MailAddress,
        action: impl FnOnce(&mut Mailbox) -> ledge_net::Result<T>,
    ) -> Result<T, Trouble> {
        self.find(address).ok_or(Trouble::Stale)?.ask(action)
    }
}

impl PostBox {
    fn new(account: MailAccount, own: &Sender<Request>) -> Self {
        let login = login(&account);
        let watcher = login.clone().ok().and_then(|login| {
            let started = Watcher::start(login, account.address.clone(), own.clone());
            started
                .inspect_err(|error| eprintln!("ledge: cannot wait for new mail: {error}"))
                .ok()
        });
        Self {
            account,
            login,
            connection: None,
            refusal: None,
            messages: Vec::new(),
            _watcher: watcher,
        }
    }

    fn ask<T>(
        &mut self,
        action: impl FnOnce(&mut Mailbox) -> ledge_net::Result<T>,
    ) -> Result<T, Trouble> {
        if let Some(trouble) = self.refusal {
            return Err(trouble);
        }
        let outcome = self.connection().and_then(|open| Ok(action(open)?));
        let trouble = outcome.as_ref().err().copied();
        self.refusal = trouble.filter(|trouble| trouble.needs_user());
        outcome
    }

    fn connection(&mut self) -> Result<&mut Mailbox, Trouble> {
        match &mut self.connection {
            Some(open) => Ok(open),
            closed => Ok(closed.insert(Mailbox::open(self.login.clone()?)?)),
        }
    }
}

fn login(account: &MailAccount) -> Result<Account, Trouble> {
    let stored = credentials::read(&account.address.credential());
    let stored = stored.ok().flatten().ok_or(Trouble::PasswordMissing)?;
    let address = account.address.clone();
    let keep = Box::new(move |old: &Secret, new: &Secret| replace(&address, old, new));
    Ok(account.with_secret(Secret::new(stored.secret), keep)?)
}

fn connect(account: &MailAccount, secret: Secret) -> Result<(), Trouble> {
    // Nothing is kept before the mailbox has accepted it.
    let login = account.with_secret(secret, Box::new(|_, _| {}))?;
    Mailbox::open(login.clone())?;
    keep(&account.address, &login.sign_in.secret()).map_err(|_| Trouble::PasswordMissing)
}

/// Does nothing for a mailbox that was removed or connected again since `old` was read.
fn replace(address: &MailAddress, old: &Secret, new: &Secret) {
    let stored = credentials::read(&address.credential());
    let is_current =
        stored.is_ok_and(|stored| stored.is_some_and(|kept| kept.secret == old.expose()));
    if is_current && let Err(error) = keep(address, new) {
        eprintln!("ledge: cannot keep the new Microsoft token: {error}");
    }
}

fn keep(address: &MailAddress, secret: &Secret) -> ledge_win::Result<()> {
    let credential = Credential {
        user: address.as_str().to_owned(),
        secret: secret.expose().to_owned(),
    };
    credentials::write(&address.credential(), &credential)
}
