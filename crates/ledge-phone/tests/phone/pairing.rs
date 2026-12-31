//! Pairing from both sides, and every way it can fail.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ledge_phone::{
    Command, CommandFailure, EventKind, PairingCommand, PairingFailure, PhoneRequest, Timing,
    Trust, VerificationKey,
};
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::support::TestResult;
use crate::support::desk::{Desk, MemoryStore, short_timing};
use crate::support::phone::{Phone, PhoneLink, connected, now_in_seconds};

const PAIR: &str = "kdeconnect.pair";

fn connect(phone: &Phone, desk: &Desk) -> TestResult<PhoneLink> {
    let link = phone.connect(desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    Ok(link)
}

fn order(desk: &Desk, phone: &Phone, command: PairingCommand) {
    desk.service
        .send(phone.id.clone(), Command::Pairing(command));
}

fn ask(link: &mut PhoneLink, desk: &Desk, timestamp: i64) -> TestResult<VerificationKey> {
    link.send(PAIR, &json!({ "pair": true, "timestamp": timestamp }))?;
    match desk.next_event()? {
        EventKind::PairingRequested(key) => Ok(key),
        other => Err(format!("{other:?}").into()),
    }
}

/// The key as KDE Connect computes it, from the two public keys and the time.
fn key_on_phone(phone: &Phone, desk: &Desk, timestamp: &Value) -> TestResult<String> {
    let store = desk.store.identity.lock().map_err(|_| "poisoned")?;
    let own = &store.as_ref().ok_or("no identity")?.certificate;
    let mut first = X509Certificate::from_der(&phone.credentials.certificate)?
        .1
        .public_key()
        .raw
        .to_vec();
    let mut second = X509Certificate::from_der(own)?.1.public_key().raw.to_vec();
    if first < second {
        std::mem::swap(&mut first, &mut second);
    }
    let hash = digest(
        &SHA256,
        &[first, second, timestamp.to_string().into_bytes()].concat(),
    );
    let [a, b, c, d, ..] = hash.as_ref() else {
        return Err("short hash".into());
    };
    Ok(format!("{a:02X}{b:02X}{c:02X}{d:02X}"))
}

#[test]
fn request_of_the_phone_is_accepted_only_with_the_key_shown() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = connect(&phone, &desk)?;
    let first = ask(&mut link, &desk, now_in_seconds()? - 5)?;
    link.send(PAIR, &json!({ "pair": false }))?;
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::RefusedByPhone)
    );
    let timestamp = now_in_seconds()?;
    let second = ask(&mut link, &desk, timestamp)?;
    assert_eq!(
        second.as_str(),
        key_on_phone(&phone, &desk, &timestamp.into())?
    );

    order(&desk, &phone, PairingCommand::Accept(first));
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::NoSuchRequest)
    );
    assert_eq!(desk.store.paired_count(), 0);
    order(&desk, &phone, PairingCommand::Accept(second));
    assert_eq!(desk.next_event()?, EventKind::Paired);
    assert_eq!(link.receive()?["body"], json!({ "pair": true }));
    assert_eq!(desk.store.paired_count(), 1);
    Ok(())
}

#[test]
fn request_of_ours_is_accepted_by_the_phone() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = connect(&phone, &desk)?;
    order(&desk, &phone, PairingCommand::Start);
    let request = link.receive()?;
    assert_eq!(request["body"]["pair"], true);
    let EventKind::PairingStarted(key) = desk.next_event()? else {
        return Err("not started".into());
    };
    assert_eq!(
        key.as_str(),
        key_on_phone(&phone, &desk, &request["body"]["timestamp"])?
    );
    order(&desk, &phone, PairingCommand::Start);
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::AlreadyPairing)
    );
    link.send(PAIR, &json!({ "pair": true }))?;
    assert_eq!(desk.next_event()?, EventKind::Paired);
    link.expect_resync()
}

#[test]
fn refusal_of_either_side_leaves_the_phone_unpaired() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = connect(&phone, &desk)?;
    ask(&mut link, &desk, now_in_seconds()?)?;
    order(&desk, &phone, PairingCommand::Reject);
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::Cancelled)
    );
    assert_eq!(link.receive()?["body"], json!({ "pair": false }));

    order(&desk, &phone, PairingCommand::Start);
    assert!(matches!(desk.next_event()?, EventKind::PairingStarted(_)));
    link.send(PAIR, &json!({ "pair": false }))?;
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::RefusedByPhone)
    );
    assert_eq!(desk.store.paired_count(), 0);
    Ok(())
}

#[test]
fn request_times_out_and_cannot_be_accepted_later() -> TestResult {
    let timing = Timing {
        pairing: Duration::from_millis(100),
        ..short_timing()
    };
    let (phone, desk) = (Phone::new()?, Desk::start_with(Arc::default(), timing)?);
    let mut link = connect(&phone, &desk)?;
    let key = ask(&mut link, &desk, now_in_seconds()?)?;
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::TimedOut)
    );
    assert_eq!(link.receive()?["body"], json!({ "pair": false }));
    order(&desk, &phone, PairingCommand::Accept(key));
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::NoSuchRequest)
    );

    order(&desk, &phone, PairingCommand::Start);
    assert!(matches!(desk.next_event()?, EventKind::PairingStarted(_)));
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::TimedOut)
    );
    link.send(PAIR, &json!({ "pair": true }))?;
    link.send(PAIR, &json!({ "pair": true, "timestamp": 0 }))?;
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::ClockSkew)
    );
    assert_eq!(desk.store.paired_count(), 0);
    Ok(())
}

#[test]
fn request_without_time_or_with_a_wrong_one_is_refused() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = connect(&phone, &desk)?;
    link.send(PAIR, &json!({ "pair": true }))?;
    link.send(PAIR, &json!({ "timestamp": now_in_seconds()? }))?;
    for skew in [-1900, 1900] {
        link.send(
            PAIR,
            &json!({ "pair": true, "timestamp": now_in_seconds()? + skew }),
        )?;
        assert_eq!(
            desk.next_event()?,
            EventKind::PairingFailed(PairingFailure::ClockSkew)
        );
    }
    Ok(())
}

#[test]
fn pairing_that_cannot_be_saved_is_refused() -> TestResult {
    let store = Arc::new(MemoryStore::default());
    let (phone, desk) = (
        Phone::new()?,
        Desk::start_with(Arc::clone(&store), short_timing())?,
    );
    let mut link = connect(&phone, &desk)?;
    let key = ask(&mut link, &desk, now_in_seconds()?)?;
    store.is_broken.store(true, Ordering::Relaxed);
    order(&desk, &phone, PairingCommand::Accept(key));
    assert_eq!(
        desk.next_event()?,
        EventKind::PairingFailed(PairingFailure::NotSaved)
    );
    assert_eq!(link.receive()?["body"], json!({ "pair": false }));
    desk.request(&phone.id, PhoneRequest::Ring);
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::NotPaired)
    );
    Ok(())
}

#[test]
fn either_side_can_unpair() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    order(&desk, &phone, PairingCommand::Unpair);
    assert_eq!(desk.next_event()?, EventKind::Unpaired);
    assert_eq!(link.receive()?["body"], json!({ "pair": false }));
    assert_eq!(desk.store.paired_count(), 0);

    link.pair(&desk)?;
    link.send(PAIR, &json!({ "pair": false }))?;
    assert_eq!(desk.next_event()?, EventKind::Unpaired);
    assert_eq!(desk.store.paired_count(), 0);
    Ok(())
}

#[test]
fn paired_phone_that_asks_again_must_be_accepted_again() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    link.send(
        PAIR,
        &json!({ "pair": true, "timestamp": now_in_seconds()? }),
    )?;
    assert_eq!(desk.next_event()?, EventKind::Unpaired);
    assert!(matches!(desk.next_event()?, EventKind::PairingRequested(_)));
    assert_eq!(desk.store.paired_count(), 0);
    Ok(())
}
