//! Conversations with a fake Discord pipe.

use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
};

use proptest::prelude::*;
use serde_json::{Value, json};

use super::{
    ChannelId, ClientId, Discord, Event, Microphone, Sound,
    frame::{Frame, Operation},
};
use crate::{Error, Secret, test_http::TestResult};

/// Small reads prove that frames cut anywhere are put together again.
const READ_BYTES: usize = 3;

type Exchange = (Operation, Value);
type Requests = Rc<RefCell<Vec<Exchange>>>;
type Responder = fn(Operation, &Value) -> Vec<Exchange>;

/// Answers each request with what `respond` gives, and times out when nothing is left to read.
struct FakePipe {
    to_read: VecDeque<u8>,
    written: Vec<u8>,
    requests: Requests,
    respond: Responder,
}

impl FakePipe {
    fn new(respond: Responder) -> Self {
        Self {
            to_read: VecDeque::new(),
            written: Vec::new(),
            requests: Rc::default(),
            respond,
        }
    }

    fn queue(&mut self, operation: Operation, payload: &[u8]) -> crate::Result<()> {
        let payload = payload.to_vec();
        self.to_read.extend(Frame { operation, payload }.encode()?);
        Ok(())
    }

    fn answer(&mut self, frame: &Frame) -> crate::Result<()> {
        let request = serde_json::from_slice(&frame.payload).unwrap_or_default();
        for (operation, content) in (self.respond)(frame.operation, &request) {
            self.queue(operation, content.to_string().as_bytes())?;
        }
        self.requests.borrow_mut().push((frame.operation, request));
        Ok(())
    }
}

impl Write for FakePipe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.extend(bytes);
        while let Some(frame) = Frame::take_from(&mut self.written).map_err(io::Error::other)? {
            self.answer(&frame).map_err(io::Error::other)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakePipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.to_read.is_empty() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let length = buffer.len().min(READ_BYTES);
        self.to_read.read(&mut buffer[..length])
    }
}

fn event(name: &str, content: &Value) -> Exchange {
    let message = json!({ "cmd": "DISPATCH", "evt": name, "data": content });
    (Operation::Message, message)
}

fn reply(request: &Value, content: &Value) -> Exchange {
    let message = json!({ "cmd": request["cmd"], "nonce": request["nonce"], "data": content });
    (Operation::Message, message)
}

/// A Discord that accepts everything, with a ping or an event before some answers.
fn accept_everything(operation: Operation, request: &Value) -> Vec<Exchange> {
    match operation {
        Operation::Handshake => vec![event("READY", &json!({ "v": 1 }))],
        Operation::Message => answer_command(request),
        _ => Vec::new(),
    }
}

fn answer_command(request: &Value) -> Vec<Exchange> {
    match request["cmd"].as_str().unwrap_or_default() {
        "AUTHORIZE" => vec![reply(request, &json!({ "code": "the-code" }))],
        "GET_VOICE_SETTINGS" => vec![reply(request, &voice_settings())],
        "SET_VOICE_SETTINGS" => vec![
            event("VOICE_SETTINGS_UPDATE", &request["args"]),
            reply(request, &request["args"]),
        ],
        "GET_SELECTED_VOICE_CHANNEL" => {
            let channel = json!({ "id": "42", "name": "Lounge\n", "type": 2 });
            vec![reply(request, &channel)]
        }
        "SUBSCRIBE" => vec![
            (Operation::Ping, json!({ "ping": 1 })),
            reply(request, &json!({ "evt": request["evt"] })),
        ],
        _ => vec![reply(request, &Value::Null)],
    }
}

fn voice_settings() -> Value {
    let microphone = json!({ "id": "mic", "name": "Mic\u{202E}" });
    json!({
        "mute": false,
        "deaf": false,
        "input": { "device_id": "default", "available_devices": [microphone] },
        "output": { "device_id": "default", "available_devices": [] }
    })
}

fn connect(respond: Responder) -> crate::Result<(Discord<FakePipe>, Requests)> {
    let pipe = FakePipe::new(respond);
    let requests = Rc::clone(&pipe.requests);
    let discord = Discord::connect(pipe, &ClientId::parse("123")?)?;
    Ok((discord, requests))
}

fn channel_id(id: &str) -> serde_json::Result<ChannelId> {
    serde_json::from_value(json!(id))
}

#[test]
fn authorize_asks_for_the_documented_scopes() -> TestResult {
    let (mut discord, requests) = connect(accept_everything)?;
    discord.authorize(&ClientId::parse("123")?)?;
    discord.authenticate(&Secret::new("token"))?;
    let requests = requests.borrow();
    assert_eq!(requests[0].1, json!({ "v": 1, "client_id": "123" }));
    let scopes = json!(["rpc", "rpc.voice.read", "rpc.voice.write"]);
    assert_eq!(requests[1].1["args"]["scopes"], scopes);
    assert_eq!(requests[2].1["args"], json!({ "access_token": "token" }));
    Ok(())
}

#[test]
fn a_partial_answer_keeps_the_other_settings() -> TestResult {
    let (mut discord, _) = connect(accept_everything)?;
    let before = discord.voice_settings()?;
    assert_eq!(before.microphone, Microphone::On);
    assert_eq!(before.input.devices[0].name.as_str(), "Mic");
    let after = discord.set_microphone(Microphone::Muted)?;
    assert_eq!(after.microphone, Microphone::Muted);
    assert_eq!(after.input, before.input);
    assert_eq!(discord.poll_event()?, Some(Event::VoiceSettings(after)));
    Ok(())
}

#[test]
fn sound_and_devices_can_be_changed() -> TestResult {
    let (mut discord, _) = connect(accept_everything)?;
    let device = discord.voice_settings()?.input.devices[0].id.clone();
    assert_eq!(discord.set_sound(Sound::Deafened)?.sound, Sound::Deafened);
    assert_eq!(discord.select_input(&device)?.input.selected, device);
    assert_eq!(discord.select_output(&device)?.output.selected, device);
    Ok(())
}

#[test]
fn hang_up_leaves_the_current_channel() -> TestResult {
    let (mut discord, requests) = connect(accept_everything)?;
    let channel = discord.voice_channel()?.ok_or("no channel")?;
    assert_eq!(channel.id, channel_id("42")?);
    assert_eq!(channel.name.as_str(), "Lounge");
    discord.hang_up()?;
    let requests = requests.borrow();
    let (_, last) = requests.last().ok_or("no request")?;
    assert_eq!(last["cmd"], "SELECT_VOICE_CHANNEL");
    assert_eq!(last["args"], json!({ "channel_id": null }));
    Ok(())
}

#[test]
fn subscriptions_follow_the_channel_and_answer_pings() -> TestResult {
    let (mut discord, requests) = connect(accept_everything)?;
    let channel = channel_id("42")?;
    discord.subscribe()?;
    discord.watch_speaking(Some(&channel))?;
    discord.watch_speaking(Some(&channel))?;
    discord.watch_speaking(None)?;
    let requests = requests.borrow();
    let events: Vec<(&Value, &Value)> = requests
        .iter()
        .filter(|(operation, _)| *operation == Operation::Message)
        .map(|(_, request)| (&request["cmd"], &request["evt"]))
        .collect();
    let (on, off) = (json!("SUBSCRIBE"), json!("UNSUBSCRIBE"));
    let (start, stop) = (json!("SPEAKING_START"), json!("SPEAKING_STOP"));
    let expected = [
        (&on, &json!("VOICE_SETTINGS_UPDATE")),
        (&on, &json!("VOICE_CHANNEL_SELECT")),
        (&on, &start),
        (&on, &stop),
        (&off, &start),
        (&off, &stop),
    ];
    assert_eq!(events, expected);
    assert!(requests.contains(&(Operation::Pong, json!({ "ping": 1 }))));
    Ok(())
}

#[test]
fn poll_event_reads_events_until_the_pipe_is_quiet() -> TestResult {
    let (mut discord, _) = connect(|_, _| {
        vec![
            event("READY", &json!({})),
            event("SPEAKING_START", &json!({ "user_id": "7" })),
            event("SPEAKING_STOP", &json!({ "user_id": "not a number" })),
            event("SPEAKING_STOP", &json!({ "user_id": "7" })),
            event("VOICE_CHANNEL_SELECT", &json!({ "channel_id": null })),
        ]
    })?;
    let user = serde_json::from_value::<super::UserId>(json!("7"))?;
    let started = Event::SpeakingStarted(user.clone());
    assert_eq!(discord.poll_event()?, Some(started));
    assert_eq!(discord.poll_event()?, Some(Event::SpeakingStopped(user)));
    assert_eq!(discord.poll_event()?, Some(Event::ChannelSelected(None)));
    assert_eq!(discord.poll_event()?, None);
    Ok(())
}

fn refuse_everything(operation: Operation, request: &Value) -> Vec<Exchange> {
    if operation == Operation::Handshake {
        return vec![event("READY", &json!({}))];
    }
    let reason = json!({ "code": 4009, "message": "Invalid\u{7} token" });
    if request["cmd"] != "AUTHENTICATE" {
        return vec![(Operation::Close, reason)];
    }
    let nonce = &request["nonce"];
    let error = json!({ "cmd": "AUTHENTICATE", "evt": "ERROR", "nonce": nonce, "data": reason });
    vec![(Operation::Message, error)]
}

#[test]
fn refusals_and_closes_carry_the_reason() -> TestResult {
    let (mut discord, _) = connect(refuse_everything)?;
    for result in [discord.authenticate(&Secret::new("old")), discord.hang_up()] {
        let Err(Error::Refused(reason)) = result else {
            return Err("expected a refusal".into());
        };
        assert_eq!(reason.as_str(), "Discord error 4009: Invalid token");
    }
    Ok(())
}

proptest! {
    #[test]
    fn garbage_from_the_pipe_never_panics(
        bytes in proptest::collection::vec(any::<u8>(), 0..64),
        payload in r#"[{}\[\]":,a-z0-9]{0,40}"#,
    ) {
        let mut pipe = FakePipe::new(|_, _| Vec::new());
        let ready = br#"{"evt":"READY"}"#;
        for content in [&ready[..], payload.as_bytes()] {
            prop_assert!(pipe.queue(Operation::Message, content).is_ok());
        }
        pipe.to_read.extend(bytes);
        let discord = ClientId::parse("1").and_then(|client_id| Discord::connect(pipe, &client_id));
        prop_assert!(discord.is_ok());
        let _event = discord.and_then(|mut discord| discord.poll_event());
    }
}
