//! The messages of every mailbox, in one list.

use ledge_net::{
    Error,
    imap::{MailSummary, MessageId, ReadState},
    microsoft::Failure,
};

use super::account::MailAddress;

/// The latest messages of a mailbox.
#[derive(Clone)]
pub struct Inbox {
    pub address: MailAddress,
    pub messages: Vec<MailSummary>,
    /// Why the messages may be old.
    pub trouble: Option<Trouble>,
}

/// A message among all the mailboxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailKey {
    pub address: MailAddress,
    pub id: MessageId,
}

/// Why a mailbox does not answer, in words that tell what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    LoginRefused,
    PasswordMissing,
    Unreachable,
    /// Microsoft ended the access.
    SignInAgain,
    SignInDeclined,
    CodeExpired,
    ApplicationRefused,
    /// Microsoft accepts the user, but not for this mailbox.
    MailboxRefused,
    /// The message was moved or deleted elsewhere.
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::LoginRefused(_) | Error::InvalidInput(_) => Self::LoginRefused,
            Error::Microsoft(failure) => failure.into(),
            Error::StaleMessage => Self::Stale,
            _ => Self::Unreachable,
        }
    }
}

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Declined => Self::SignInDeclined,
            Failure::CodeExpired => Self::CodeExpired,
            Failure::ApplicationRefused => Self::ApplicationRefused,
            Failure::AccessEnded => Self::SignInAgain,
            Failure::MailboxRefused => Self::MailboxRefused,
        }
    }
}

impl Trouble {
    /// True when asking again without the user is useless.
    pub const fn needs_user(self) -> bool {
        matches!(self, Self::LoginRefused | Self::SignInAgain)
    }

    pub const fn sentence(self) -> &'static str {
        match self {
            Self::LoginRefused => "The server refused the address or the app password.",
            Self::PasswordMissing => {
                "The password is missing. Remove this mailbox and connect it again."
            }
            Self::Unreachable => "The mail server does not answer. Ledge tries again by itself.",
            Self::SignInAgain => "Sign in again. Microsoft ended the access to this mailbox.",
            Self::SignInDeclined => "The access was refused in the Microsoft page.",
            Self::CodeExpired => "The code has expired. Sign in again to get a new one.",
            Self::ApplicationRefused => {
                "Microsoft refused the application. Check its id, and steps 2 and 3."
            }
            Self::MailboxRefused => {
                "Microsoft refused this mailbox. Check the address, and that Outlook.com allows IMAP."
            }
            Self::Stale => "This message is no longer in the inbox.",
        }
    }
}

impl Inbox {
    pub fn unread(&self) -> usize {
        let is_unread = |message: &&MailSummary| message.state == ReadState::Unread;
        self.messages.iter().filter(is_unread).count()
    }

    /// Shows a change before the server confirms it.
    pub fn mark_read(&mut self, id: MessageId) {
        for message in &mut self.messages {
            if message.id == id {
                message.state = ReadState::Read;
            }
        }
    }

    pub fn remove(&mut self, id: MessageId) {
        self.messages.retain(|message| message.id != id);
    }
}

/// The messages to show, newest first. `account` limits them to one mailbox.
pub fn select(
    inboxes: &[Inbox],
    filter: Filter,
    account: Option<&MailAddress>,
) -> Vec<(MailKey, MailSummary)> {
    let mut messages: Vec<(MailKey, MailSummary)> = inboxes
        .iter()
        .filter(|inbox| account.is_none_or(|wanted| *wanted == inbox.address))
        .flat_map(|inbox| {
            inbox.messages.iter().map(|message| {
                let address = inbox.address.clone();
                (
                    MailKey {
                        address,
                        id: message.id,
                    },
                    message.clone(),
                )
            })
        })
        .filter(|(_, message)| filter == Filter::All || message.state == ReadState::Unread)
        .collect();
    messages.sort_by_key(|(_, message)| std::cmp::Reverse(message.date));
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ended_microsoft_access_waits_for_the_user() {
        let ended = Trouble::from(Error::Microsoft(Failure::AccessEnded));
        assert_eq!(ended, Trouble::SignInAgain);
        assert!(ended.needs_user());
        let refused = Trouble::from(Error::Microsoft(Failure::MailboxRefused));
        assert!(!refused.needs_user());
    }
}
