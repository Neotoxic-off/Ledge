//! What Ledge knows about one phone, built from the events of its connection.

use std::collections::BTreeMap;

use ledge_phone::{
    Alert, BatteryLevel, BatteryStatus, Call, CallState, DeviceId, EventKind, Notification,
    PairingFailure, PhoneClipboard, PowerSource, TextMessage, ThreadId, Trust, VerificationKey,
};

const MAX_NOTIFICATIONS: usize = 100;
const MAX_MESSAGES: usize = 1000;

#[derive(Clone)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub link: Link,
    pub trust: Trust,
    pub pairing: Pairing,
    pub battery: Option<BatteryStatus>,
    /// Newest first.
    pub notifications: Vec<Notification>,
    /// Those that arrived since the panel was last open.
    pub unseen: usize,
    /// Oldest first, of every thread.
    pub messages: Vec<TextMessage>,
    pub call: Option<Call>,
    /// Copied on the phone and not yet here.
    pub clipboard: Option<String>,
    /// The files on their way to this computer.
    pub incoming: Vec<Incoming>,
    /// The last thing that worked or failed.
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Connected,
    Away,
}

/// Both sides must show the same key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pairing {
    Idle,
    AskedByPhone(VerificationKey),
    AskedHere(VerificationKey),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    pub name: String,
    pub received: u64,
    pub size: u64,
}

impl Device {
    /// A phone paired earlier and not seen yet.
    pub const fn away(id: DeviceId, name: String) -> Self {
        Self {
            id,
            name,
            link: Link::Away,
            trust: Trust::Paired,
            pairing: Pairing::Idle,
            battery: None,
            notifications: Vec::new(),
            unseen: 0,
            messages: Vec::new(),
            call: None,
            clipboard: None,
            incoming: Vec::new(),
            notice: None,
        }
    }

    pub fn take(&mut self, event: EventKind) {
        match event {
            EventKind::Connected { name, trust } => {
                self.name = name;
                self.trust = trust;
                self.link = Link::Connected;
            }
            EventKind::Disconnected => self.disconnect(),
            EventKind::PairingRequested(key) => {
                self.pairing = Pairing::AskedByPhone(key);
                // Shown in the bar too: the phone waits for half a minute only.
                self.unseen += 1;
            }
            EventKind::PairingStarted(key) => self.pairing = Pairing::AskedHere(key),
            EventKind::Paired => {
                self.pairing = Pairing::Idle;
                self.trust = Trust::Paired;
            }
            EventKind::PairingFailed(failure) => {
                self.pairing = Pairing::Idle;
                self.notice = Some(pairing_failure(failure).to_owned());
            }
            EventKind::Unpaired => self.trust = Trust::Unpaired,
            EventKind::UnpairingNotSaved(_) => {
                self.notice = Some("The phone will be known again at the next start.".to_owned());
            }
            other => self.take_content(other),
        }
    }

    fn take_content(&mut self, event: EventKind) {
        match event {
            EventKind::Battery(battery) => self.battery = Some(battery),
            EventKind::Notification(notification) => self.add_notification(notification),
            EventKind::NotificationRemoved(id) => self.notifications.retain(|n| n.id != id),
            EventKind::TextMessages(messages) => self.add_messages(messages),
            EventKind::Clipboard(PhoneClipboard::Copied(text)) => self.clipboard = Some(text),
            EventKind::Call(call) => {
                self.call = Some(call).filter(|call| call.state == CallState::Ringing);
            }
            other => self.take_transfer(other),
        }
    }

    fn take_transfer(&mut self, event: EventKind) {
        match event {
            EventKind::FileProgress {
                name,
                received,
                size,
            } => {
                self.incoming.retain(|known| known.name != name);
                if received < size {
                    self.incoming.push(Incoming {
                        name,
                        received,
                        size,
                    });
                }
            }
            EventKind::FileReceived(path) => {
                self.notice = Some(format!("Received {}", file_name(&path)));
            }
            EventKind::FileReceiveFailed { name, failure } => {
                self.incoming.retain(|known| known.name != name);
                self.notice = Some(format!("Could not receive {name}: {failure}."));
            }
            EventKind::FileSent(path) => {
                self.notice = Some(format!("Sent {}", file_name(&path)));
            }
            EventKind::FileSendFailed { path, failure } => {
                let name = file_name(&path);
                self.notice = Some(format!("Could not send {name}: {failure}."));
            }
            EventKind::CommandFailed(failure) => {
                self.notice = Some(format!("That did not work: {failure}."));
            }
            _ => {}
        }
    }

    /// The phone sends its notifications again when it comes back.
    fn disconnect(&mut self) {
        self.link = Link::Away;
        self.pairing = Pairing::Idle;
        self.notifications.clear();
        self.unseen = 0;
        self.call = None;
        self.incoming.clear();
    }

    fn add_notification(&mut self, latest: Notification) {
        self.notifications.retain(|known| known.id != latest.id);
        if latest.alert == Alert::New {
            self.unseen += 1;
        }
        self.notifications.insert(0, latest);
        self.notifications.truncate(MAX_NOTIFICATIONS);
    }

    fn add_messages(&mut self, latest: Vec<TextMessage>) {
        for message in latest {
            self.messages.retain(|known| known.id != message.id);
            self.messages.push(message);
        }
        self.messages.sort_by_key(|message| message.date);
        let surplus = self.messages.len().saturating_sub(MAX_MESSAGES);
        self.messages.drain(..surplus);
    }

    /// The last message of each thread, newest first.
    pub fn threads(&self) -> Vec<&TextMessage> {
        let last: BTreeMap<i64, &TextMessage> = self
            .messages
            .iter()
            .map(|message| (message.thread.0, message))
            .collect();
        let mut threads: Vec<&TextMessage> = last.into_values().collect();
        threads.sort_by_key(|message| std::cmp::Reverse(message.date));
        threads
    }

    /// Oldest first.
    pub fn thread(&self, thread: ThreadId) -> impl Iterator<Item = &TextMessage> {
        self.messages
            .iter()
            .filter(move |message| message.thread == thread)
    }

    pub fn status(&self) -> String {
        match (self.link, self.battery) {
            (Link::Away, _) => "Not connected".to_owned(),
            (Link::Connected, Some(battery)) => format!("Connected{}", battery_text(battery)),
            (Link::Connected, None) => "Connected".to_owned(),
        }
    }
}

/// The name of the caller, or the number.
pub fn caller(call: &Call) -> &str {
    match (call.contact.as_str(), call.number.as_str()) {
        ("", "") => "Unknown caller",
        ("", number) => number,
        (contact, _) => contact,
    }
}

fn battery_text(battery: BatteryStatus) -> String {
    let BatteryLevel::Known(percent) = battery.level else {
        return String::new();
    };
    let source = match battery.source {
        PowerSource::Charger => ", charging",
        PowerSource::Battery => "",
    };
    format!(", battery {}%{source}", percent.get())
}

const fn pairing_failure(failure: PairingFailure) -> &'static str {
    match failure {
        PairingFailure::TimedOut => "Nobody answered in time.",
        PairingFailure::RefusedByPhone => "The phone refused.",
        PairingFailure::Cancelled => "The pairing was cancelled.",
        PairingFailure::ClockSkew => {
            "Set the clocks of the phone and of this computer, then try again."
        }
        PairingFailure::NotSaved => "The pairing could not be saved.",
    }
}

fn file_name(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use ledge_phone::{ContactAddress, Direction, MessageId, ReadState, UnixMillis};

    use super::*;

    fn phone() -> serde_json::Result<Device> {
        let id = serde_json::from_value("0123456789abcdef0123456789abcdef".into())?;
        Ok(Device::away(id, "Phone".to_owned()))
    }

    fn message(id: i64, thread: i64, date: i64) -> TextMessage {
        TextMessage {
            id: MessageId(id),
            thread: ThreadId(thread),
            contacts: vec![ContactAddress("123".to_owned())],
            body: format!("message {id}"),
            date: UnixMillis(date),
            direction: Direction::Received,
            state: ReadState::Read,
            sim: None,
            attachment_count: 0,
        }
    }

    #[test]
    fn each_thread_shows_its_last_message() -> serde_json::Result<()> {
        let mut phone = phone()?;
        phone.take(EventKind::TextMessages(vec![
            message(1, 1, 10),
            message(2, 2, 20),
            message(3, 1, 30),
        ]));
        phone.take(EventKind::TextMessages(vec![message(3, 1, 30)]));
        let threads: Vec<i64> = phone.threads().iter().map(|last| last.id.0).collect();
        assert_eq!(threads, [3, 2]);
        assert_eq!(phone.thread(ThreadId(1)).count(), 2);
        Ok(())
    }

    #[test]
    fn a_call_is_shown_only_while_it_rings() -> serde_json::Result<()> {
        let mut phone = phone()?;
        let call = |state| {
            EventKind::Call(Call {
                state,
                contact: String::new(),
                number: "123".to_owned(),
            })
        };
        phone.take(call(CallState::Ringing));
        assert_eq!(phone.call.as_ref().map(caller), Some("123"));
        phone.take(call(CallState::Talking));
        assert_eq!(phone.call, None);
        Ok(())
    }

    #[test]
    fn a_file_disappears_when_it_is_complete() -> serde_json::Result<()> {
        let mut phone = phone()?;
        let progress = |received| EventKind::FileProgress {
            name: "a.jpg".to_owned(),
            received,
            size: 10,
        };
        phone.take(progress(0));
        phone.take(progress(5));
        assert_eq!(phone.incoming.len(), 1);
        phone.take(progress(10));
        assert_eq!(phone.incoming, []);
        Ok(())
    }
}
