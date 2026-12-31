//! Every feature, from the packet of the phone to the event and from the request to the packet.

use ledge_phone::{
    Alert, BatteryLevel, Call, CallState, ChargeWarning, ContactAddress, EventKind, MessageLimit,
    Notification, PhoneClipboard, PhoneRequest, PowerSource, Removal, SimId, ThreadId, UnixMillis,
};
use serde_json::{Value, json};

use crate::support::TestResult;
use crate::support::desk::Desk;
use crate::support::phone::Phone;

const NOTIFICATION: &str = "kdeconnect.notification";
const ICON_HASH: &str = "d97f60d052bf11d1e88821e04fff0007";

fn chat_notification() -> Value {
    json!({
        "id": "0|chat|7", "appName": "Chat", "title": "Ada", "text": "Hello", "time": "1631436143331",
        "isClearable": true, "silent": false, "requestReplyId": "reply-1", "actions": ["Mark as read"],
        "conversation": [{ "sender": "Ada", "content": "Hello" }], "payloadHash": ICON_HASH,
    })
}

fn next_notification(desk: &Desk) -> TestResult<Notification> {
    match desk.next_event()? {
        EventKind::Notification(notification) => Ok(notification),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn notification_is_shown_then_answered_run_and_dismissed() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    link.send(NOTIFICATION, &chat_notification())?;
    let shown = next_notification(&desk)?;
    assert_eq!(
        (shown.title.as_str(), shown.text.as_str()),
        ("Ada", "Hello")
    );
    assert_eq!((shown.alert, shown.removal), (Alert::New, Removal::Allowed));
    assert_eq!(shown.conversation.len(), 1);

    let reply_id = shown.reply_id.ok_or("no reply id")?;
    desk.request(
        &phone.id,
        PhoneRequest::ReplyToNotification {
            reply_id,
            message: "Hi\n\"you\"".into(),
        },
    );
    let reply = json!({ "requestReplyId": "reply-1", "message": "Hi\n\"you\"" });
    assert_eq!(link.receive()?["body"], reply);

    let action = shown.actions.into_iter().next().ok_or("no action")?;
    desk.request(
        &phone.id,
        PhoneRequest::RunNotificationAction {
            id: shown.id.clone(),
            action,
        },
    );
    assert_eq!(
        link.receive()?["body"],
        json!({ "key": "0|chat|7", "action": "Mark as read" })
    );

    desk.request(
        &phone.id,
        PhoneRequest::DismissNotification(shown.id.clone()),
    );
    assert_eq!(link.receive()?["body"], json!({ "cancel": "0|chat|7" }));
    link.send(NOTIFICATION, &json!({ "id": "0|chat|7", "isCancel": true }))?;
    assert_eq!(desk.next_event()?, EventKind::NotificationRemoved(shown.id));
    Ok(())
}

#[test]
fn notification_icon_is_fetched_when_it_is_a_small_png() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), &[7; 5000]].concat();
    link.offer(
        NOTIFICATION,
        &chat_notification(),
        5008,
        phone.serve(png.clone())?,
    )?;
    let hash = next_notification(&desk)?.icon.ok_or("no icon")?;
    assert_eq!(
        desk.next_event()?,
        EventKind::NotificationIcon { hash, png }
    );

    link.offer(
        NOTIFICATION,
        &chat_notification(),
        5,
        phone.serve(b"<svg>".to_vec())?,
    )?;
    next_notification(&desk)?;
    link.offer(NOTIFICATION, &chat_notification(), 10_000_000, 1)?;
    next_notification(&desk)?;
    link.send("kdeconnect.battery", &json!({ "currentCharge": 1 }))?;
    assert!(matches!(desk.next_event()?, EventKind::Battery(_)));
    Ok(())
}

#[test]
fn text_messages_are_listed() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    desk.request(&phone.id, PhoneRequest::ListThreads);
    assert_eq!(
        link.receive()?["type"],
        "kdeconnect.sms.request_conversations"
    );
    let message = json!({
        "_id": 1, "thread_id": 42, "addresses": [{ "address": "+331" }], "body": "Hey", "date": 5, "type": 1,
        "read": 1, "sub_id": 2, "event": 1,
    });
    link.send(
        "kdeconnect.sms.messages",
        &json!({ "version": 2, "messages": [message] }),
    )?;
    let EventKind::TextMessages(messages) = desk.next_event()? else {
        return Err("no message".into());
    };
    assert_eq!(
        messages.first().map(|first| (first.thread, first.sim)),
        Some((ThreadId(42), Some(SimId(2))))
    );

    Ok(())
}

#[test]
fn text_messages_are_requested_and_sent() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    let (thread, limit) = (ThreadId(42), MessageLimit(20));
    desk.request(
        &phone.id,
        PhoneRequest::ListMessages {
            thread,
            before: Some(UnixMillis(5)),
            limit,
        },
    );
    let query = json!({ "threadID": 42, "rangeStartTimestamp": 5, "numberToRequest": 20 });
    assert_eq!(link.receive()?["body"], query);

    let recipients = vec![ContactAddress("+331".into())];
    desk.request(
        &phone.id,
        PhoneRequest::SendTextMessage {
            recipients,
            body: "Yo".into(),
            sim: Some(SimId(2)),
        },
    );
    let sent = json!({ "version": 2, "addresses": [{ "address": "+331" }], "messageBody": "Yo", "subID": 2 });
    assert_eq!(link.receive()?["body"], sent);
    Ok(())
}

#[test]
fn clipboard_goes_both_ways() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    link.send("kdeconnect.clipboard", &json!({ "content": "from phone" }))?;
    let copied = PhoneClipboard::Copied("from phone".into());
    assert_eq!(desk.next_event()?, EventKind::Clipboard(copied));
    desk.request(&phone.id, PhoneRequest::SetClipboard("from desk".into()));
    let packet = link.receive()?;
    assert_eq!(
        (&packet["type"], &packet["body"]["content"]),
        (&"kdeconnect.clipboard".into(), &"from desk".into())
    );
    Ok(())
}

#[test]
fn call_is_shown_and_silenced() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    link.send(
        "kdeconnect.telephony",
        &json!({ "event": "ringing", "contactName": "Ada", "phoneNumber": "123" }),
    )?;
    let call = Call {
        state: CallState::Ringing,
        contact: "Ada".into(),
        number: "123".into(),
    };
    assert_eq!(desk.next_event()?, EventKind::Call(call));
    desk.request(&phone.id, PhoneRequest::MuteRinger);
    assert_eq!(link.receive()?["type"], "kdeconnect.telephony.request_mute");
    Ok(())
}

#[test]
fn battery_is_reported() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    let body = json!({ "currentCharge": 15, "isCharging": false, "thresholdEvent": 1 });
    link.send("kdeconnect.battery", &body)?;
    let EventKind::Battery(status) = desk.next_event()? else {
        return Err("no battery".into());
    };
    assert!(matches!(status.level, BatteryLevel::Known(percent) if percent.get() == 15));
    assert_eq!(
        (status.source, status.warning),
        (PowerSource::Battery, ChargeWarning::Low)
    );
    Ok(())
}
