//! The mail commands of a signed-in connection with the inbox selected.

use std::collections::BTreeMap;

use imap_proto::{Capability, Response, ResponseCode};

use super::{
    Mail, MessageCount, MessageId, Page, PageRequest,
    fetched::Fetched,
    framing::MAX_LITERAL_BYTES,
    message,
    session::{Session, Transport},
    trash,
};
use crate::{Error, Result};

const MAX_PAGE: u32 = 100;
const MAX_HEADER_BYTES: usize = 16 * 1024;

pub(super) struct Client<S> {
    pub(super) session: Session<S>,
    capabilities: Vec<String>,
    uid_validity: u32,
}

impl<S: Transport> Client<S> {
    /// `sign_in` runs between the greeting and the first command.
    pub(super) fn open(
        stream: S,
        sign_in: impl FnOnce(&mut Session<S>) -> Result<()>,
    ) -> Result<Self> {
        let mut session = Session::open(stream)?;
        sign_in(&mut session)?;
        let capabilities = read_capabilities(&mut session)?;
        let uid_validity = select_inbox(&mut session)?;
        Ok(Self {
            session,
            capabilities,
            uid_validity,
        })
    }

    pub(super) fn list(&mut self, request: PageRequest) -> Result<Page> {
        self.session.command("NOOP")?;
        self.session.acknowledge_mail();
        let total = self.session.inbox_size();
        let newest = total.saturating_sub(request.skip.0);
        let count = request.count.0.min(MAX_PAGE);
        let mut found = BTreeMap::new();
        if newest > 0 && count > 0 {
            let oldest = newest.saturating_sub(count - 1).max(1);
            let uid_validity = self.uid_validity;
            let command = format!(
                "FETCH {oldest}:{newest} (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)]<0.{MAX_HEADER_BYTES}>)"
            );
            self.session.query(&command, |response| {
                if let Response::Fetch(number, attributes) = response
                    && (oldest..=newest).contains(number)
                    && let Some(fetched) = Fetched::from_attributes(attributes)
                    && !fetched.is_deleted
                {
                    let uid = fetched.uid;
                    let id = MessageId { uid_validity, uid };
                    let summary = message::parse_summary(id, fetched.state, fetched.content);
                    found.insert(*number, summary);
                }
            })?;
        }
        Ok(Page {
            messages: found.into_values().rev().collect(),
            total: MessageCount(total),
        })
    }

    pub(super) fn read(&mut self, id: MessageId) -> Result<Mail> {
        self.check(id)?;
        let mut mail = None;
        let command = format!(
            "UID FETCH {} (UID FLAGS BODY.PEEK[]<0.{MAX_LITERAL_BYTES}>)",
            id.uid
        );
        self.session.query(&command, |response| {
            if let Response::Fetch(_, attributes) = response
                && let Some(fetched) = Fetched::from_attributes(attributes)
                && fetched.uid == id.uid
            {
                mail = Some(message::parse_mail(id, fetched.state, fetched.content));
            }
        })?;
        mail.ok_or(Error::StaleMessage)
    }

    pub(super) fn mark_read(&mut self, id: MessageId) -> Result<()> {
        self.check(id)?;
        self.add_flag(id, "\\Seen")
    }

    pub(super) fn delete(&mut self, id: MessageId) -> Result<()> {
        self.check(id)?;
        let uid = id.uid;
        if let Some(trash) = trash::find(&mut self.session)? {
            if self.supports("MOVE") {
                return self.session.command(&format!("UID MOVE {uid} {trash}"));
            }
            self.session.command(&format!("UID COPY {uid} {trash}"))?;
        }
        self.add_flag(id, "\\Deleted")?;
        // A plain EXPUNGE would also remove mail that another program marked, so without UIDPLUS the mark stays.
        if self.supports("UIDPLUS") {
            self.session.command(&format!("UID EXPUNGE {uid}"))?;
        }
        Ok(())
    }

    pub(super) fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|name| name == capability)
    }

    fn add_flag(&mut self, id: MessageId, flag: &str) -> Result<()> {
        let command = format!("UID STORE {} +FLAGS.SILENT ({flag})", id.uid);
        self.session.command(&command)
    }

    fn check(&self, id: MessageId) -> Result<()> {
        if id.uid_validity == self.uid_validity {
            Ok(())
        } else {
            Err(Error::StaleMessage)
        }
    }
}

fn read_capabilities<S: Transport>(session: &mut Session<S>) -> Result<Vec<String>> {
    let mut capabilities = Vec::new();
    session.query("CAPABILITY", |response| {
        if let Response::Capabilities(listed) = response {
            capabilities = listed.iter().filter_map(capability_name).collect();
        }
    })?;
    Ok(capabilities)
}

fn capability_name(capability: &Capability<'_>) -> Option<String> {
    match capability {
        Capability::Atom(name) => Some(name.to_ascii_uppercase()),
        _ => None,
    }
}

/// Returns the UIDVALIDITY of the inbox.
fn select_inbox<S: Transport>(session: &mut Session<S>) -> Result<u32> {
    let mut uid_validity = None;
    session.query("SELECT INBOX", |response| {
        if let Response::Data { outcome, .. } = response
            && let Some(ResponseCode::UidValidity(value)) = outcome.code
        {
            uid_validity = Some(value);
        }
    })?;
    session.acknowledge_mail();
    uid_validity.ok_or(Error::Protocol("the mail server sent no UIDVALIDITY"))
}
