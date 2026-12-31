//! Files in both directions.

use std::fs;
use std::io;
use std::path::PathBuf;

use ledge_phone::{Command, EventKind, TransferFailure};
use serde_json::json;

use crate::support::TestResult;
use crate::support::desk::{Desk, FREE_BYTES, NO_FILES};
use crate::support::phone::{Phone, PhoneLink};

const SHARE: &str = "kdeconnect.share.request";

fn offer(link: &mut PhoneLink, name: &str, size: i64, port: u16) -> io::Result<()> {
    link.offer(
        SHARE,
        &json!({ "filename": name, "open": true, "numberOfFiles": 1 }),
        size,
        port,
    )
}

fn received_path(desk: &Desk) -> TestResult<PathBuf> {
    match desk.next_event()? {
        EventKind::FileReceived(path) => Ok(path),
        other => Err(format!("{other:?}").into()),
    }
}

fn receive_failure(desk: &Desk) -> TestResult<TransferFailure> {
    match desk.next_event()? {
        EventKind::FileReceiveFailed { failure, .. } => Ok(failure),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn received_file_keeps_its_content_is_marked_and_overwrites_nothing() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    let content: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    for expected in ["photo.jpg", "photo (1).jpg", "photo (2).jpg"] {
        offer(
            &mut link,
            "photo.jpg",
            300_000,
            phone.serve(content.clone())?,
        )?;
        let path = received_path(&desk)?;
        assert_eq!(path, desk.folder.join(expected));
        assert_eq!(fs::read(&path)?, content);
        let mark = fs::read_to_string(format!("{}:Zone.Identifier", path.display()))?;
        assert!(mark.contains("ZoneId=3"));
    }
    assert_eq!(
        desk.file_names()?,
        ["photo (1).jpg", "photo (2).jpg", "photo.jpg"]
    );
    Ok(())
}

#[test]
fn empty_file_comes_without_payload() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    link.send(SHARE, &json!({ "filename": "empty.txt" }))?;
    assert_eq!(fs::metadata(received_path(&desk)?)?.len(), 0);
    Ok(())
}

#[test]
fn hostile_name_never_leaves_the_folder() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    for name in [
        "a.txt:hidden",
        "NUL",
        "com1.txt",
        "x.",
        "x ",
        "..",
        "a\u{0}b",
        "",
    ] {
        offer(&mut link, name, 1, phone.serve(vec![1])?)?;
        assert_eq!(
            receive_failure(&desk)?,
            TransferFailure::ForbiddenName,
            "{name}"
        );
    }
    for name in [r"..\..\evil.bat", "../../evil.bat", r"C:\Windows\evil.bat"] {
        offer(&mut link, name, 1, phone.serve(vec![1])?)?;
        assert_eq!(
            received_path(&desk)?.parent(),
            Some(desk.folder.as_path()),
            "{name}"
        );
    }
    assert_eq!(
        desk.file_names()?,
        ["evil (1).bat", "evil (2).bat", "evil.bat"]
    );
    Ok(())
}

#[test]
fn declared_size_is_enforced() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    offer(&mut link, "short", 10, phone.serve(vec![1; 4])?)?;
    let is_short = |failure| {
        matches!(
            failure,
            TransferFailure::Io(_) | TransferFailure::Incomplete { .. }
        )
    };
    assert!(is_short(receive_failure(&desk)?));
    offer(&mut link, "huge", i64::try_from(FREE_BYTES)? + 1, 1)?;
    assert_eq!(receive_failure(&desk)?, TransferFailure::NoSpace);
    offer(&mut link, "endless", -1, 1)?;
    assert_eq!(receive_failure(&desk)?, TransferFailure::UnknownSize);
    assert_eq!(desk.file_names()?, NO_FILES);

    offer(&mut link, "long", 10, phone.serve(vec![1; 50_000])?)?;
    assert_eq!(fs::read(received_path(&desk)?)?, [1; 10]);
    Ok(())
}

#[test]
fn sent_files_arrive_in_order() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let mut link = phone.pair(&desk)?;
    let content: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    let paths = ["a.bin", "b.bin"].map(|name| desk.folder.join(name));
    for path in &paths {
        fs::write(path, &content)?;
        desk.service
            .send(phone.id.clone(), Command::SendFile(path.clone()));
    }
    for path in paths {
        let packet = link.receive()?;
        assert_eq!(
            Some(
                packet["body"]["filename"]
                    .as_str()
                    .unwrap_or_default()
                    .as_ref()
            ),
            path.file_name()
        );
        assert_eq!(packet["payloadSize"], 300_000);
        assert_eq!(phone.fetch(&packet)?, content);
        assert_eq!(desk.next_event()?, EventKind::FileSent(path));
    }
    Ok(())
}

#[test]
fn file_that_cannot_be_sent_is_reported() -> TestResult {
    let (phone, desk) = (Phone::new()?, Desk::start()?);
    let missing = desk.folder.join("missing");
    let send = |path: &PathBuf| {
        desk.service
            .send(phone.id.clone(), Command::SendFile(path.clone()));
    };
    send(&missing);
    let failed = |failure| EventKind::FileSendFailed {
        path: missing.clone(),
        failure,
    };
    assert_eq!(desk.next_event()?, failed(TransferFailure::NotPaired));
    let mut link = phone.pair(&desk)?;
    send(&missing);
    assert_eq!(
        desk.next_event()?,
        failed(TransferFailure::Io(io::ErrorKind::NotFound))
    );

    let empty = desk.folder.join("empty");
    fs::write(&empty, "")?;
    send(&empty);
    let packet = link.receive()?;
    assert!(packet.get("payloadSize").is_none() && packet.get("payloadTransferInfo").is_none());
    assert_eq!(desk.next_event()?, EventKind::FileSent(empty));
    Ok(())
}
