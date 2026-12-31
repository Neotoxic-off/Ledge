//! Signs in to a Microsoft mailbox, on a thread of its own because the user has minutes to do it.

use std::{
    io,
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread,
};

use ledge_net::{
    Error, Secret,
    microsoft::{Failure, Prompt},
};
use ledge_win::clipboard;

use super::{
    Connection, Mail,
    account::{MailAccount, oauth},
    worker::{Request, Update},
};
use crate::worker::Reporter;

/// The page where the user registers their own application.
const REGISTRATION_PAGE: &str =
    "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade";
/// Registering needs a directory, which comes with this account.
const AZURE_PAGE: &str = "https://azure.microsoft.com/free";

/// A sign-in that began. The thread ends soon after this is dropped.
pub struct SignIn {
    pub account: MailAccount,
    /// `None` until Microsoft gives a code.
    pub prompt: Option<Prompt>,
    _life: Sender<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicrosoftLink {
    Azure,
    Registration,
    /// Where the user types the code.
    SignIn,
}

impl Mail {
    pub(super) fn sign_in(&self, account: MailAccount) {
        let (life, stop) = channel();
        let mut state = self.state.borrow_mut();
        state.connection = Connection::Checking;
        state.sign_in = Some(SignIn {
            account: account.clone(),
            prompt: None,
            _life: life,
        });
        drop(state);
        self.worker.request(Request::SignIn(account, stop));
    }

    pub(super) fn open_microsoft(&self, link: MicrosoftLink) {
        let page = match link {
            MicrosoftLink::Azure => AZURE_PAGE.to_owned(),
            MicrosoftLink::Registration => REGISTRATION_PAGE.to_owned(),
            MicrosoftLink::SignIn => {
                let state = self.state.borrow();
                let sign_in = state.sign_in.as_ref();
                let Some(prompt) = sign_in.and_then(|sign_in| sign_in.prompt.as_ref()) else {
                    return;
                };
                // The browser hides the panel, and the code with it.
                if let Err(error) = clipboard::set_text(prompt.code()) {
                    eprintln!("ledge: cannot copy the code: {error}");
                }
                prompt.page().to_owned()
            }
        };
        self.open_link(page);
    }
}

pub fn start(
    account: MailAccount,
    stop: Receiver<()>,
    worker: Sender<Request>,
    reporter: Reporter<Update>,
) -> io::Result<()> {
    thread::Builder::new()
        .name("ledge mail sign-in".to_owned())
        .spawn(move || run(account, &stop, &worker, &reporter))?;
    Ok(())
}

fn run(
    account: MailAccount,
    stop: &Receiver<()>,
    worker: &Sender<Request>,
    reporter: &Reporter<Update>,
) {
    let outcome = obtain(&account, stop, reporter);
    if is_cancelled(stop) {
        return;
    }
    let is_heard = match outcome {
        Ok(refresh) => worker.send(Request::Connect(account, refresh)).is_ok(),
        Err(error) => reporter.report(Update::Connected(Err(error.into()))),
    };
    if !is_heard {
        eprintln!("ledge: the mail stopped during a sign-in");
    }
}

/// Returns the refresh token.
fn obtain(
    account: &MailAccount,
    stop: &Receiver<()>,
    reporter: &Reporter<Update>,
) -> ledge_net::Result<Secret> {
    let oauth = oauth(account.server.application().unwrap_or_default())?;
    let code = oauth.ask_code()?;
    if is_cancelled(stop) || !reporter.report(Update::Prompt(code.prompt.clone())) {
        return Err(Error::Cancelled);
    }
    let tokens = oauth.wait(&code, stop)?;
    tokens.refresh.ok_or(Failure::ApplicationRefused.into())
}

fn is_cancelled(stop: &Receiver<()>) -> bool {
    stop.try_recv() != Err(TryRecvError::Empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::mail::account::{MailAddress, MailServer};

    #[test]
    fn dropping_the_sign_in_cancels_it() -> Result<(), Box<dyn std::error::Error>> {
        let (life, stop) = channel();
        let address = MailAddress::parse("a@outlook.com").ok_or("not an address")?;
        let sign_in = SignIn {
            account: MailAccount {
                address,
                server: MailServer::Outlook(String::new()),
            },
            prompt: None,
            _life: life,
        };
        assert!(!is_cancelled(&stop));
        drop(sign_in);
        assert!(is_cancelled(&stop));
        Ok(())
    }
}
