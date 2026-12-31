//! What a stranger on the network may try.

use std::io::Write;
use std::net::{Ipv4Addr, TcpStream, UdpSocket};

use ledge_phone::{Command, EventKind, PhoneRequest, TransferFailure, Trust};
use rustls::version::TLS13;
use serde_json::json;

use crate::support::TestResult;
use crate::support::desk::{Desk, NO_FILES};
use crate::support::phone::{Phone, PhoneLink, connected, packet};

/// Whether the pairing survived and the link still carries packets both ways.
fn assert_still_paired(link: &mut PhoneLink, desk: &Desk) -> TestResult {
    link.send("kdeconnect.battery", &json!({ "currentCharge": 50 }))?;
    assert!(matches!(desk.next_event()?, EventKind::Battery(_)));
    desk.request(&link.id, PhoneRequest::Ring);
    assert_eq!(link.receive()?["type"], "kdeconnect.findmyphone.request");
    assert_eq!(desk.store.paired_count(), 1);
    Ok(())
}

#[test]
fn identity_that_changes_after_tls_is_refused() -> TestResult {
    let (victim, attacker, desk) = (Phone::new()?, Phone::new()?, Desk::start()?);
    let mut link = victim.pair(&desk)?;
    let mut takes_id_after = attacker.clone();
    takes_id_after.secure.id.clone_from(&victim.plain.id);
    let mut takes_id_before = attacker.clone();
    takes_id_before.plain.id.clone_from(&victim.plain.id);
    let mut takes_both = takes_id_before.clone();
    takes_both.secure.id.clone_from(&victim.plain.id);
    let mut other_version = attacker.clone();
    other_version.secure.version = 9;
    let mut unknown_id = attacker.clone();
    unknown_id.secure.id = "x".repeat(32);
    for liar in [
        takes_id_after,
        takes_id_before,
        takes_both,
        other_version,
        unknown_id,
    ] {
        assert!(
            liar.is_refused(&desk),
            "{:?} then {:?}",
            liar.plain,
            liar.secure
        );
        let modern = Phone {
            tls_version: &TLS13,
            ..liar
        };
        assert!(modern.is_refused(&desk));
    }
    assert_still_paired(&mut link, &desk)
}

#[test]
fn certificate_of_another_id_is_refused() -> TestResult {
    let (first, second, desk) = (Phone::new()?, Phone::new()?, Desk::start()?);
    let liar = Phone {
        credentials: second.credentials,
        ..first
    };
    assert!(liar.is_refused(&desk));
    Ok(())
}

#[test]
fn right_certificate_with_the_wrong_key_is_refused() -> TestResult {
    let (victim, attacker, desk) = (Phone::new()?, Phone::new()?, Desk::start()?);
    let mut link = victim.pair(&desk)?;
    let mut thief = victim.clone();
    thief.credentials.private_key = attacker.credentials.private_key;
    assert!(thief.is_refused(&desk));
    assert!(thief.announce(&desk).is_err());
    let modern = Phone {
        tls_version: &TLS13,
        ..thief
    };
    assert!(modern.is_refused(&desk));
    assert!(
        modern
            .announce(&desk)
            .map_or(true, |mut stolen| stolen.receive().is_err())
    );
    assert_still_paired(&mut link, &desk)
}

/// A certificate made by the attacker for the id of the victim.
fn forged(victim: &Phone) -> TestResult<Phone> {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let mut parameters = rcgen::CertificateParams::default();
    parameters.distinguished_name = rcgen::DistinguishedName::new();
    parameters
        .distinguished_name
        .push(rcgen::DnType::CommonName, victim.id.as_str());
    let mut phone = victim.clone();
    phone.credentials.certificate = parameters.self_signed(&key)?.der().to_vec();
    phone.credentials.private_key = key.serialize_der();
    Ok(phone)
}

#[test]
fn changed_certificate_is_refused_after_pairing_and_beside_a_live_link() -> TestResult {
    let (victim, desk) = (Phone::new()?, Desk::start()?);
    let attacker = forged(&victim)?;
    let mut link = victim.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    assert!(attacker.is_refused(&desk));
    link.pair(&desk)?;
    assert!(attacker.is_refused(&desk));
    assert_still_paired(&mut link, &desk)?;
    drop(link);
    assert_eq!(desk.next_event()?, EventKind::Disconnected);
    assert!(attacker.is_refused(&desk));
    Ok(())
}

#[test]
fn payload_needs_the_certificate_of_the_phone_both_ways() -> TestResult {
    let (victim, desk) = (Phone::new()?, Desk::start()?);
    let mut link = victim.pair(&desk)?;
    let mut thief = victim.clone();
    thief.credentials.private_key = Phone::new()?.credentials.private_key;
    for attacker in [forged(&victim)?, thief] {
        let port = attacker.serve(b"evil".to_vec())?;
        link.offer(
            "kdeconnect.share.request",
            &json!({ "filename": "a" }),
            4,
            port,
        )?;
        let event = desk.next_event()?;
        assert!(matches!(
            event,
            EventKind::FileReceiveFailed {
                failure: TransferFailure::Io(_),
                ..
            }
        ));
        assert_eq!(desk.file_names()?, NO_FILES);

        let secret = desk.folder.join("secret");
        std::fs::write(&secret, "secret")?;
        desk.service
            .send(victim.id.clone(), Command::SendFile(secret.clone()));
        assert!(attacker.fetch(&link.receive()?).is_err());
        assert!(matches!(
            desk.next_event()?,
            EventKind::FileSendFailed { .. }
        ));
        std::fs::remove_file(secret)?;
    }
    Ok(())
}

#[test]
fn old_protocol_and_foreign_target_are_refused() -> TestResult {
    let (honest, desk) = (Phone::new()?, Desk::start()?);
    for version in [7, 0, -8] {
        let mut old = honest.clone();
        old.plain.version = version;
        old.secure.version = version;
        assert!(old.is_refused(&desk), "{version}");
    }
    let mut late_downgrade = honest.clone();
    late_downgrade.secure.version = 7;
    assert!(late_downgrade.is_refused(&desk));

    let mut tcp = TcpStream::connect(desk.packet_address())?;
    let body =
        json!({ "deviceId": honest.id, "protocolVersion": 8, "targetDeviceId": "y".repeat(32) });
    writeln!(tcp, "{}", packet("kdeconnect.identity", &body))?;
    assert_eq!(std::io::Read::read(&mut tcp, &mut [0; 16]).unwrap_or(0), 0);
    Ok(())
}

#[test]
fn packets_of_an_unpaired_phone_have_no_effect() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    link.send("kdeconnect.clipboard", &json!({ "content": "evil" }))?;
    link.send("kdeconnect.battery", &json!({ "currentCharge": 1 }))?;
    link.send(
        "kdeconnect.notification",
        &json!({ "id": "1", "title": "evil" }),
    )?;
    link.offer(
        "kdeconnect.share.request",
        &json!({ "filename": "evil" }),
        4,
        phone.serve(vec![0; 4])?,
    )?;
    assert_eq!(link.receive()?["body"], json!({ "pair": false }));
    link.pair(&desk)?;
    assert_eq!(desk.file_names()?, NO_FILES);
    Ok(())
}

#[test]
fn junk_leaves_the_pairing_intact() -> TestResult {
    let (victim, stranger, desk) = (Phone::new()?, Phone::new()?, Desk::start()?);
    let mut link = victim.pair(&desk)?;
    let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let discovery = desk.discovery_address()?;
    let unpair =
        json!({ "pair": false, "deviceId": victim.id, "protocolVersion": 8, "tcpPort": 1 });
    let forged_pair = packet("kdeconnect.pair", &unpair).to_string();
    let junk = [
        forged_pair.as_bytes(),
        b"",
        b"{",
        b"\n\n\n",
        &[0xFF; 9000],
        &[b'['; 8000],
    ];
    for datagram in junk.iter().cycle().take(5000) {
        udp.send_to(datagram, discovery)?;
    }
    let mut noisy = stranger.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    // The service hangs up in the middle of this, so later writes may fail.
    let sent = (0..5000)
        .take_while(|_| noisy.send_line(forged_pair.as_bytes()).is_ok())
        .count();
    assert!(sent > 0);
    assert_eq!(desk.next_event()?, EventKind::Disconnected);

    // The first one would be a valid farewell of the phone itself.
    for line in junk.iter().skip(1).cycle().take(3000) {
        link.send_line(line)?;
    }
    link.send_line(&vec![b'x'; 5_000_000])?;
    assert_still_paired(&mut link, &desk)
}

#[test]
fn oversized_or_slow_identity_is_cut() -> TestResult {
    let desk = Desk::start()?;
    let mut long = TcpStream::connect(desk.packet_address())?;
    long.write_all(&[b'a'; 9000])?;
    assert_eq!(std::io::Read::read(&mut long, &mut [0; 16]).unwrap_or(0), 0);
    let mut mute = TcpStream::connect(desk.packet_address())?;
    assert_eq!(std::io::Read::read(&mut mute, &mut [0; 16]).unwrap_or(0), 0);
    let mut unpaired = Phone::new()?.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    for _ in 0..70 {
        // The service hangs up before the last ones.
        unpaired.send_line(&[b'x'; 9000]).ok();
    }
    assert_eq!(desk.next_event()?, EventKind::Disconnected);
    Ok(())
}

#[test]
fn only_forty_two_strangers_are_kept() -> TestResult {
    let desk = Desk::start()?;
    let mut links = Vec::new();
    for _ in 0..42 {
        links.push(Phone::new()?.connect(&desk)?);
        assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    }
    assert!(Phone::new()?.is_refused(&desk));
    drop(links.pop());
    assert_eq!(desk.next_event()?, EventKind::Disconnected);
    let _next = Phone::new()?.connect(&desk)?;
    assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
    Ok(())
}
