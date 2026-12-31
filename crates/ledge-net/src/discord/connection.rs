//! Requests, answers and events over one pipe.

use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    event::RawEvent,
    frame::{Frame, Operation},
};
use crate::{Error, PlainText, Result, error::is_timeout};

const MAX_WAITING_EVENTS: usize = 256;
const READ_BYTES: usize = 8 * 1024;
/// Keeps a pipe whose reads give up at once from using a whole processor core.
const RETRY_PAUSE: Duration = Duration::from_millis(5);
const DISPATCH: &str = "DISPATCH";
const ERROR: &str = "ERROR";

pub(super) struct Request<'a> {
    pub(super) command: &'a str,
    pub(super) event: Option<&'a str>,
    pub(super) arguments: Value,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    cmd: String,
    evt: Option<String>,
    nonce: Option<String>,
    data: Value,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Refusal {
    code: i64,
    message: PlainText,
}

pub(super) struct Connection<P> {
    pipe: P,
    /// Keeps a frame cut by a read timeout until the rest arrives.
    buffer: Vec<u8>,
    events: VecDeque<RawEvent>,
    last_nonce: u64,
}

impl<P: Read + Write> Connection<P> {
    pub(super) fn new(pipe: P) -> Self {
        Self {
            pipe,
            buffer: Vec::new(),
            events: VecDeque::new(),
            last_nonce: 0,
        }
    }

    /// Sends the first frame and waits for the event `ready`.
    pub(super) fn greet(&mut self, greeting: &Value, ready: &str, timeout: Duration) -> Result<()> {
        self.send(Operation::Handshake, greeting.to_string().into_bytes())?;
        self.wait_for(timeout, |message| message.evt.as_deref() == Some(ready))
            .map(drop)
    }

    /// Sends a request and waits for its answer.
    pub(super) fn call(&mut self, request: &Request<'_>, timeout: Duration) -> Result<Value> {
        self.last_nonce += 1;
        let nonce = self.last_nonce.to_string();
        let mut content = json!({
            "cmd": request.command,
            "args": request.arguments,
            "nonce": nonce,
        });
        if let Some(event) = request.event {
            content["evt"] = json!(event);
        }
        self.send(Operation::Message, content.to_string().into_bytes())?;
        self.wait_for(timeout, |message| message.nonce.as_ref() == Some(&nonce))
    }

    /// The next event, or `None` when a read of the pipe timed out.
    pub(super) fn next_event(&mut self) -> Result<Option<RawEvent>> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(Some(event));
            }
            let Some(message) = self.receive()? else {
                return Ok(None);
            };
            self.keep_event(message);
        }
    }

    /// Reads until a message matches, keeping the events that come before it.
    fn wait_for(
        &mut self,
        timeout: Duration,
        is_expected: impl Fn(&Message) -> bool,
    ) -> Result<Value> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let Some(message) = self.receive()? else {
                thread::sleep(RETRY_PAUSE);
                continue;
            };
            let is_error = message.evt.as_deref() == Some(ERROR);
            // An error with another nonce answers an older request that timed out.
            if is_error && (is_expected(&message) || message.nonce.is_none()) {
                return Err(refusal(message.data));
            }
            if is_expected(&message) {
                return Ok(message.data);
            }
            self.keep_event(message);
        }
        Err(Error::Io(io::ErrorKind::TimedOut.into()))
    }

    fn keep_event(&mut self, message: Message) {
        if message.cmd != DISPATCH {
            return;
        }
        let event = message
            .evt
            .and_then(|name| RawEvent::parse(&name, message.data));
        if self.events.len() == MAX_WAITING_EVENTS {
            self.events.pop_front();
        }
        self.events.extend(event);
    }

    fn send(&mut self, operation: Operation, payload: Vec<u8>) -> Result<()> {
        let frame = Frame { operation, payload };
        self.pipe.write_all(&frame.encode()?)?;
        Ok(self.pipe.flush()?)
    }

    /// The next message, or `None` when a read timed out.
    fn receive(&mut self) -> Result<Option<Message>> {
        loop {
            while let Some(frame) = Frame::take_from(&mut self.buffer)? {
                if let Some(message) = self.handle(frame)? {
                    return Ok(Some(message));
                }
            }
            match self.fill_buffer() {
                Err(error) if is_timeout(&error) => return Ok(None),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                filled => {
                    if filled? == 0 {
                        return Err(Error::Closed);
                    }
                }
            }
        }
    }

    fn handle(&mut self, frame: Frame) -> Result<Option<Message>> {
        match frame.operation {
            Operation::Message => serde_json::from_slice(&frame.payload)
                .map(Some)
                .map_err(|_| Error::Protocol("the Discord message is not valid")),
            Operation::Ping => self.send(Operation::Pong, frame.payload).map(|()| None),
            Operation::Close => {
                let reason = serde_json::from_slice(&frame.payload).unwrap_or_default();
                Err(refusal(reason))
            }
            Operation::Handshake | Operation::Pong | Operation::Unknown(_) => Ok(None),
        }
    }

    fn fill_buffer(&mut self) -> io::Result<usize> {
        let mut chunk = [0; READ_BYTES];
        let read = self.pipe.read(&mut chunk)?;
        self.buffer.extend(&chunk[..read]);
        Ok(read)
    }
}

fn refusal(content: Value) -> Error {
    let Refusal { code, message } = serde_json::from_value(content).unwrap_or_default();
    Error::Refused(PlainText::line(&format!("Discord error {code}: {message}")))
}
