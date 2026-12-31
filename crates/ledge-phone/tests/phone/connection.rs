//! Finding phones, keeping links alive and stopping.

use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ledge_phone::{
    Command, CommandFailure, DeviceId, EventKind, Identity, PhoneRequest, Timing, Trust,
};
use rustls::version::TLS13;
use serde_json::Value;

use crate::support::TestResult;
use crate::support::desk::{Desk, short_timing};
use crate::support::phone::{Phone, connected};

/// A phone that installed KDE Connect before it used elliptic curves.
fn rsa_phone() -> TestResult<Phone> {
    Ok(Phone::from(Identity {
        device_id: DeviceId::try_from("rsaphone000000000000000000000000".to_owned())?,
        certificate: include_bytes!("../fixtures/rsa_phone.crt.der").to_vec(),
        private_key: include_bytes!("../fixtures/rsa_phone.key.der").to_vec(),
    }))
}

fn p384_phone() -> TestResult<Phone> {
    let mut identity = Identity::generate(SystemTime::now())?;
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384)?;
    let mut parameters = rcgen::CertificateParams::default();
    parameters.distinguished_name = rcgen::DistinguishedName::new();
    parameters
        .distinguished_name
        .push(rcgen::DnType::CommonName, identity.device_id.as_str());
    identity.certificate = parameters.self_signed(&key)?.der().to_vec();
    identity.private_key = key.serialize_der();
    Ok(Phone::from(identity))
}

#[test]
fn phones_with_every_kind_of_key_and_tls_connect_both_ways() -> TestResult {
    let desk = Desk::start()?;
    let modern = Phone {
        tls_version: &TLS13,
        ..Phone::new()?
    };
    let modern_rsa = Phone {
        tls_version: &TLS13,
        ..rsa_phone()?
    };
    for phone in [
        Phone::new()?,
        modern,
        p384_phone()?,
        rsa_phone()?,
        modern_rsa,
    ] {
        let called = phone.connect(&desk)?;
        assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
        drop(called);
        assert_eq!(desk.next_event()?, EventKind::Disconnected);
        let heard = phone.announce(&desk)?;
        assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
        drop(heard);
        assert_eq!(desk.next_event()?, EventKind::Disconnected);
    }
    Ok(())
}

#[test]
fn service_announces_itself_at_start_and_on_demand() -> TestResult {
    let desk = Desk::start()?;
    desk.service.announce();
    for _ in 0..2 {
        let mut datagram = [0; 8192];
        let (length, _) = desk.announcements.recv_from(&mut datagram)?;
        let packet: Value = serde_json::from_slice(&datagram[..length])?;
        assert_eq!(packet["type"], "kdeconnect.identity");
        assert_eq!(
            packet["body"]["deviceId"],
            desk.service.device_id().as_str()
        );
        assert_eq!(packet["body"]["tcpPort"], desk.service.packet_port());
        assert_eq!(packet["body"]["protocolVersion"], 8);
    }
    Ok(())
}

#[test]
fn paired_phone_is_still_paired_after_a_restart_and_is_looked_for_when_it_leaves() -> TestResult {
    let phone = Phone::new()?;
    let desk = Desk::start()?;
    let link = phone.pair(&desk)?;
    let store = Arc::clone(&desk.store);
    let own_id = desk.service.device_id().clone();
    drop((desk, link));

    let restarted = Desk::start_with(store, short_timing())?;
    assert_eq!(restarted.service.device_id(), &own_id);
    restarted.announcements.recv_from(&mut [0; 8192])?;
    let mut again = phone.connect(&restarted)?;
    assert_eq!(restarted.next_event()?, connected(Trust::Paired));
    again.expect_resync()?;
    drop(again);
    assert_eq!(restarted.next_event()?, EventKind::Disconnected);
    restarted.announcements.recv_from(&mut [0; 8192])?;
    Ok(())
}

#[test]
fn new_link_of_the_same_phone_replaces_the_old_one() -> TestResult {
    let phone = Phone::new()?;
    let desk = Desk::start()?;
    let mut old = phone.pair(&desk)?;
    let mut new = phone.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Paired));
    new.expect_resync()?;
    assert!(old.receive().is_err());
    desk.request(&phone.id, PhoneRequest::Ring);
    assert_eq!(new.receive()?["type"], "kdeconnect.findmyphone.request");
    desk.assert_no_event();
    Ok(())
}

#[test]
fn silent_link_is_probed_with_an_empty_line() -> TestResult {
    let timing = Timing {
        idle: Duration::from_millis(50),
        ..short_timing()
    };
    let desk = Desk::start_with(Arc::default(), timing)?;
    let mut link = Phone::new()?.connect(&desk)?;
    assert_eq!(link.receive_line()?, "\n");
    Ok(())
}

#[test]
fn dropping_the_service_closes_links_and_frees_ports() -> TestResult {
    let desk = Desk::start()?;
    let mut link = Phone::new()?.connect(&desk)?;
    // This one never says anything.
    let _mute = TcpStream::connect(desk.packet_address())?;
    let (packets, discovery) = (desk.packet_address(), desk.discovery_address()?);
    drop(desk);
    assert!(link.receive().is_err());
    TcpListener::bind(packets)?;
    UdpSocket::bind(discovery)?;
    Ok(())
}

#[test]
fn command_for_an_absent_or_unpaired_phone_fails() -> TestResult {
    let desk = Desk::start()?;
    let phone = Phone::new()?;
    desk.service
        .send(phone.id.clone(), Command::Request(PhoneRequest::Ring));
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::NotConnected)
    );
    let _link = phone.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    desk.service
        .send(phone.id, Command::Request(PhoneRequest::Ring));
    assert_eq!(
        desk.next_event()?,
        EventKind::CommandFailed(CommandFailure::NotPaired)
    );
    Ok(())
}
