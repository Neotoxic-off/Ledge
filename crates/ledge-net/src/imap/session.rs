//! Tagged commands and their answers, over any stream.

use std::{
    io::{self, Read, Write},
    time::Duration,
};

use imap_proto::{MailboxDatum, Outcome, Response, Status};

use super::framing::ResponseReader;
use crate::{Error, PlainText, Result};

pub(super) const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSES: usize = 10_000;
const FETCH: &[u8] = b" FETCH ";

pub(super) trait Transport: Read + Write {
    fn set_read_timeout(&mut self, timeout: Duration) -> io::Result<()>;
}

pub(super) struct Tag(String);

/// Where reading the answers to a command stops.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Until {
    Completed,
    /// The server waits for more input.
    Ready,
}

pub(super) struct Session<S> {
    stream: S,
    reader: ResponseReader,
    last_tag: u32,
    inbox: InboxSize,
}

/// Size of the inbox, followed through what the server announces during any command.
#[derive(Default)]
struct InboxSize {
    now: u32,
    known_to_caller: u32,
}

impl<S: Transport> Session<S> {
    /// Reads the greeting. Nothing was sent yet.
    pub(super) fn open(stream: S) -> Result<Self> {
        let mut session = Self {
            stream,
            reader: ResponseReader::default(),
            last_tag: 0,
            inbox: InboxSize::default(),
        };
        let greeting = session.reader.read(&mut session.stream)?;
        let Some(Response::Data { status, .. }) = parse(&greeting)? else {
            return Err(Error::Protocol("the mail server did not greet"));
        };
        match status {
            Status::Ok => Ok(session),
            Status::Bye => Err(Error::Closed),
            _ => Err(Error::Protocol("the mail server did not greet")),
        }
    }

    pub(super) fn command(&mut self, command: &str) -> Result<()> {
        self.query(command, |_| {})
    }

    /// Sends a command and gives every answer but the last to `on_response`.
    pub(super) fn query(
        &mut self,
        command: &str,
        on_response: impl FnMut(&Response<'_>),
    ) -> Result<()> {
        let tag = self.send(command)?;
        self.finish(&tag, Until::Completed, on_response)?;
        Ok(())
    }

    pub(super) fn send(&mut self, command: &str) -> Result<Tag> {
        self.last_tag += 1;
        let tag = Tag(format!("L{}", self.last_tag));
        self.write_line(&format!("{} {command}", tag.0))?;
        Ok(tag)
    }

    pub(super) fn write_line(&mut self, line: &str) -> Result<()> {
        self.stream.write_all(format!("{line}\r\n").as_bytes())?;
        Ok(self.stream.flush()?)
    }

    /// Returns where it stopped: a server can complete a command without asking for more.
    pub(super) fn finish(
        &mut self,
        tag: &Tag,
        until: Until,
        mut on_response: impl FnMut(&Response<'_>),
    ) -> Result<Until> {
        for _ in 0..MAX_RESPONSES {
            let raw = self.reader.read(&mut self.stream)?;
            let Some(response) = parse(&raw)? else {
                continue;
            };
            self.inbox.follow(&response)?;
            match &response {
                Response::Done {
                    tag: answered,
                    status,
                    outcome,
                } if answered.0 == tag.0 => {
                    return completion(status, outcome).map(|()| Until::Completed);
                }
                Response::Continue(_) if until == Until::Ready => return Ok(Until::Ready),
                response => on_response(response),
            }
        }
        Err(Error::TooLarge("the mail server answer"))
    }

    /// Reads one announcement, or fails with a timeout error.
    pub(super) fn listen(&mut self, timeout: Duration) -> Result<()> {
        self.stream.set_read_timeout(timeout)?;
        let raw = self.reader.read(&mut self.stream);
        self.stream.set_read_timeout(ANSWER_TIMEOUT)?;
        match parse(&raw?)? {
            Some(response) => self.inbox.follow(&response),
            None => Ok(()),
        }
    }

    pub(super) fn inbox_size(&self) -> u32 {
        self.inbox.now
    }

    pub(super) fn has_new_mail(&self) -> bool {
        self.inbox.now > self.inbox.known_to_caller
    }

    /// The caller now knows about every message in the inbox.
    pub(super) fn acknowledge_mail(&mut self) {
        self.inbox.known_to_caller = self.inbox.now;
    }
}

impl InboxSize {
    fn follow(&mut self, response: &Response<'_>) -> Result<()> {
        match response {
            Response::MailboxData(MailboxDatum::Exists(count)) => self.now = *count,
            Response::Expunge(_) => {
                self.now = self.now.saturating_sub(1);
                self.known_to_caller = self.known_to_caller.min(self.now);
            }
            Response::Data {
                status: Status::Bye,
                ..
            } => return Err(Error::Closed),
            _ => {}
        }
        Ok(())
    }
}

/// `None` for an announcement that `imap-proto` does not know, which a client must ignore.
fn parse(raw: &[u8]) -> Result<Option<Response<'_>>> {
    let is_fetch = raw.windows(FETCH.len()).any(|bytes| bytes == FETCH);
    match Response::parse(raw) {
        Ok((_, response)) => Ok(Some(response)),
        Err(_) if raw.starts_with(b"* ") && !is_fetch => Ok(None),
        Err(_) => Err(Error::Protocol("the mail server answer is not valid IMAP")),
    }
}

fn completion(status: &Status, outcome: &Outcome<'_>) -> Result<()> {
    if *status == Status::Ok {
        return Ok(());
    }
    let reason = outcome.information.as_deref().unwrap_or("no reason given");
    Err(Error::Refused(PlainText::line(reason)))
}
