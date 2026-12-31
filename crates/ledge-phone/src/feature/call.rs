//! Phone calls.

use serde::Deserialize;

use super::MAX_LINE_CHARS;
use crate::event::EventKind;
use crate::lenient::Flag;
use crate::text::clean_line;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CallState {
    Ringing,
    Talking,
    Missed,
    Ended,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Call {
    pub state: CallState,
    /// Empty when the phone does not say.
    pub contact: String,
    /// Empty when the phone does not say.
    pub number: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum TelephonyEvent {
    Ringing,
    Talking,
    MissedCall,
    /// Text messages come with their own packets.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TelephonyBody {
    event: TelephonyEvent,
    contact_name: Option<String>,
    phone_number: Option<String>,
    is_cancel: Option<Flag>,
}

pub(super) fn read(body: TelephonyBody) -> Option<EventKind> {
    let state = match body.event {
        TelephonyEvent::Other => return None,
        _ if Flag::is_set(body.is_cancel) => CallState::Ended,
        TelephonyEvent::Ringing => CallState::Ringing,
        TelephonyEvent::Talking => CallState::Talking,
        TelephonyEvent::MissedCall => CallState::Missed,
    };
    let line = |raw: Option<String>| clean_line(&raw.unwrap_or_default(), MAX_LINE_CHARS);
    Some(EventKind::Call(Call {
        state,
        contact: line(body.contact_name),
        number: line(body.phone_number),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;
    use serde_json::{Value, json};

    fn state(body: &Value) -> Option<CallState> {
        match super::super::read_json(PacketKind::Telephony, body)? {
            EventKind::Call(call) => Some(call.state),
            _ => None,
        }
    }

    #[test]
    fn call_state_follows_the_event_and_its_end() {
        assert_eq!(
            state(&json!({ "event": "ringing" })),
            Some(CallState::Ringing)
        );
        assert_eq!(
            state(&json!({ "event": "missedCall" })),
            Some(CallState::Missed)
        );
        assert_eq!(
            state(&json!({ "event": "talking", "isCancel": "true" })),
            Some(CallState::Ended)
        );
        assert_eq!(state(&json!({ "event": "sms" })), None);
    }
}
