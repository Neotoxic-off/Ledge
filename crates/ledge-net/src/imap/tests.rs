//! Whole conversations with the fake IMAP server.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener},
    thread,
    time::{Duration, Instant},
};

use rustls::RootCertStore;

use super::{
    Completeness, IdleOutcome, MessageCount, MessageId, Page, PageRequest, ReadState,
    fake_server::{Certificate, FakeServer, PASSWORD, Reaction},
    tls,
};
use crate::{Error, test_http::TestResult};

const HEADERS: &str = "From: Ann <ann@example.com>\r\nSubject: Hi\r\n\r\n";
const SHORT_WAIT: Duration = Duration::from_millis(50);
const LONG_WAIT: Duration = Duration::from_secs(20);

fn inbox(count: u32) -> Vec<Reaction> {
    let selected = format!("* {count} EXISTS\r\n* OK [UIDVALIDITY 7] valid\r\n");
    vec![
        Reaction::Answer("CAPABILITY", "* CAPABILITY IMAP4rev1 IDLE MOVE\r\n".into()),
        Reaction::Answer("SELECT INBOX", selected),
    ]
}

fn with(mut reactions: Vec<Reaction>, more: impl IntoIterator<Item = Reaction>) -> Vec<Reaction> {
    reactions.extend(more);
    reactions
}

fn fetched(number: u32, flags: &str, section: &str, content: &str) -> String {
    let uid = number + 100;
    let length = content.len();
    format!(
        "* {number} FETCH (UID {uid} FLAGS ({flags}) BODY[{section}]<0> {{{length}}}\r\n{content})\r\n"
    )
}

fn first(count: u32) -> PageRequest {
    PageRequest {
        skip: MessageCount(0),
        count: MessageCount(count),
    }
}

fn message(number: u32) -> MessageId {
    MessageId {
        uid_validity: 7,
        uid: number + 100,
    }
}

/// The commands after the four that open the mailbox, without their tags.
fn commands(server: FakeServer) -> TestResult<Vec<String>> {
    let received = server.received()?;
    let commands = received.iter().filter_map(|line| line.split_once(' '));
    Ok(commands
        .map(|(_, command)| command.to_owned())
        .skip(3)
        .collect())
}

#[test]
fn a_bad_certificate_gets_no_byte_of_the_credentials() -> TestResult {
    for certificate in [
        Certificate::SelfSigned,
        Certificate::Expired,
        Certificate::WrongHost,
    ] {
        let server = FakeServer::start(certificate, inbox(0))?;
        assert!(matches!(server.connect(), Err(Error::Tls(_))));
        assert_eq!(server.received()?, Vec::<String>::new());
    }
    Ok(())
}

#[test]
fn a_server_without_tls_gets_no_byte_of_the_credentials() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address: SocketAddr = listener.local_addr()?;
    let server = thread::spawn(move || -> std::io::Result<Vec<u8>> {
        let (mut socket, _) = listener.accept()?;
        socket.write_all(b"* OK ready, no TLS here\r\n")?;
        socket.set_read_timeout(Some(SHORT_WAIT))?;
        let mut received = vec![0; 4096];
        let length = socket.read(&mut received)?;
        received.truncate(length);
        Ok(received)
    });
    let result = tls::connect_with_roots(&[address], "mail.test", RootCertStore::empty());
    assert!(matches!(result, Err(Error::Tls(_))));
    let received = server.join().map_err(|_| "the server panicked")??;
    let password = PASSWORD.as_bytes();
    assert!(
        !received
            .windows(password.len())
            .any(|bytes| bytes == password)
    );
    Ok(())
}

#[test]
fn login_quotes_the_password() -> TestResult {
    let server = FakeServer::start(Certificate::Valid, inbox(0))?;
    drop(server.connect()?);
    let received = server.received()?;
    assert_eq!(received[0], r#"L1 LOGIN "me@mail.test" "app \"pass\\word""#);
    Ok(())
}

#[test]
fn a_refused_login_has_its_own_error() -> TestResult {
    let server = FakeServer::start(Certificate::Valid, vec![Reaction::Refuse("LOGIN")])?;
    let Err(error) = server.connect() else {
        return Err("the login was accepted".into());
    };
    assert!(matches!(error, Error::LoginRefused(ref reason) if reason.as_str() == "refused"));
    assert!(!format!("{error:?}").contains("pass"));
    Ok(())
}

#[test]
fn list_gives_the_newest_first_and_skips_deleted_mail() -> TestResult {
    let section = "HEADER.FIELDS (FROM SUBJECT DATE)";
    let answers = [
        fetched(3, "\\Seen", section, HEADERS),
        fetched(4, "\\Deleted", section, HEADERS),
        "* 3 FETCH (FLAGS (\\Seen))\r\n".into(),
        fetched(5, "", section, HEADERS),
    ];
    let reactions = with(inbox(5), [Reaction::Answer("FETCH 3:5", answers.concat())]);
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    let page = server.connect()?.list(first(3))?;
    assert_eq!(page.total, MessageCount(5));
    let found: Vec<(MessageId, ReadState)> = page
        .messages
        .iter()
        .map(|summary| (summary.id, summary.state))
        .collect();
    let expected = [
        (message(5), ReadState::Unread),
        (message(3), ReadState::Read),
    ];
    assert_eq!(found, expected);
    assert_eq!(page.messages[0].sender_name.as_str(), "Ann");
    Ok(())
}

#[test]
fn list_asks_for_the_requested_page_only() -> TestResult {
    for (skip, count, expected) in [
        (0, 1, Some("FETCH 150:150 ")),
        (149, 10, Some("FETCH 1:1 ")),
        (10, 1_000, Some("FETCH 41:140 ")),
        (150, 10, None),
        (0, 0, None),
    ] {
        let server = FakeServer::start(Certificate::Valid, inbox(150))?;
        let page = server.connect()?.list(PageRequest {
            skip: MessageCount(skip),
            count: MessageCount(count),
        })?;
        let total = MessageCount(150);
        let messages = Vec::new();
        assert_eq!(page, Page { messages, total });
        let commands = commands(server)?;
        let command = commands.get(1).map(String::as_str);
        assert_eq!(command.is_some(), expected.is_some());
        assert!(
            command
                .unwrap_or_default()
                .starts_with(expected.unwrap_or_default())
        );
    }
    Ok(())
}

#[test]
fn read_gives_the_text_and_marks_nothing() -> TestResult {
    let answer = fetched(1, "", "", &format!("{HEADERS}Hello\r\n"));
    let reactions = with(inbox(1), [Reaction::Answer("UID FETCH 101 ", answer)]);
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    let mail = server.connect()?.read(message(1))?;
    assert_eq!(mail.text.as_str(), "Hello");
    assert_eq!(mail.summary.subject.as_str(), "Hi");
    assert_eq!(mail.completeness, Completeness::Whole);
    let commands = commands(server)?;
    assert!(commands[0].contains("BODY.PEEK[]<0."), "{}", commands[0]);
    Ok(())
}

#[test]
fn read_reports_a_missing_or_renumbered_message() -> TestResult {
    let server = FakeServer::start(Certificate::Valid, inbox(1))?;
    let mut mailbox = server.connect()?;
    let renumbered = MessageId {
        uid_validity: 6,
        uid: 101,
    };
    for id in [message(9), renumbered] {
        assert!(matches!(mailbox.read(id), Err(Error::StaleMessage)));
    }
    Ok(())
}

#[test]
fn mark_read_sets_the_seen_flag() -> TestResult {
    let server = FakeServer::start(Certificate::Valid, inbox(1))?;
    server.connect()?.mark_read(message(1))?;
    let expected = "UID STORE 101 +FLAGS.SILENT (\\Seen)";
    assert_eq!(commands(server)?, [expected]);
    Ok(())
}

#[test]
fn delete_moves_to_the_marked_trash_folder() -> TestResult {
    let folders = "* LIST (\\HasNoChildren) \"/\" \"Trash\"\r\n\
                   * LIST (\\HasNoChildren \\Trash) \"/\" \"[Gmail]/Corbeille\"\r\n";
    let reactions = with(inbox(1), [Reaction::Answer("LIST", folders.into())]);
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    server.connect()?.delete(message(1))?;
    let expected = "UID MOVE 101 \"[Gmail]/Corbeille\"";
    assert_eq!(commands(server)?[1], expected);
    Ok(())
}

/// The commands that delete a message on a server without MOVE.
fn delete_without_move(capabilities: &str, folders: &str) -> TestResult<Vec<String>> {
    let capabilities = format!("* CAPABILITY IMAP4rev1{capabilities}\r\n");
    let special = vec![
        Reaction::Answer("CAPABILITY", capabilities),
        Reaction::Answer("LIST", folders.to_owned()),
    ];
    let server = FakeServer::start(Certificate::Valid, with(special, inbox(1)))?;
    server.connect()?.delete(message(1))?;
    Ok(commands(server)?.split_off(1))
}

#[test]
fn delete_without_move_copies_then_removes_only_that_message() -> TestResult {
    let folder = "* LIST (\\HasNoChildren) \".\" INBOX.Trash\r\n";
    let commands = delete_without_move(" UIDPLUS", folder)?;
    let expected = [
        "UID COPY 101 \"INBOX.Trash\"",
        "UID STORE 101 +FLAGS.SILENT (\\Deleted)",
        "UID EXPUNGE 101",
    ];
    assert_eq!(commands, expected);
    Ok(())
}

#[test]
fn delete_without_trash_or_uidplus_only_marks_the_message() -> TestResult {
    let unusable = "* LIST (\\Noselect \\Trash) \"/\" \"Trash\"\r\n";
    let commands = delete_without_move("", unusable)?;
    assert_eq!(commands, ["UID STORE 101 +FLAGS.SILENT (\\Deleted)"]);
    Ok(())
}

#[test]
fn idle_returns_at_once_when_mail_arrives() -> TestResult {
    let new_mail = Reaction::Answer("IDLE", "* 2 EXISTS\r\n".into());
    let server = FakeServer::start(Certificate::Valid, with(inbox(1), [new_mail]))?;
    let mut mailbox = server.connect()?;
    let start = Instant::now();
    assert_eq!(mailbox.idle(LONG_WAIT)?, IdleOutcome::NewMail);
    assert!(start.elapsed() < LONG_WAIT);
    Ok(())
}

#[test]
fn idle_ends_quietly_and_leaves_the_connection_usable() -> TestResult {
    let server = FakeServer::start(Certificate::Valid, inbox(1))?;
    let mut mailbox = server.connect()?;
    assert_eq!(mailbox.idle(SHORT_WAIT)?, IdleOutcome::Quiet);
    assert_eq!(mailbox.list(first(0))?.total, MessageCount(1));
    drop(mailbox);
    assert_eq!(commands(server)?, ["IDLE", "NOOP"]);
    Ok(())
}

#[test]
fn idle_without_server_support_has_its_own_error() -> TestResult {
    let plain = Reaction::Answer("CAPABILITY", "* CAPABILITY IMAP4rev1\r\n".into());
    let server = FakeServer::start(Certificate::Valid, with(vec![plain], inbox(1)))?;
    let result = server.connect()?.idle(SHORT_WAIT);
    assert!(matches!(result, Err(Error::Unsupported("IDLE"))));
    Ok(())
}

#[test]
fn a_lost_connection_is_made_again() -> TestResult {
    let reactions = with(vec![Reaction::HangUp("NOOP")], inbox(3));
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    assert_eq!(server.connect()?.list(first(0))?.total, MessageCount(3));
    let logins = server.received()?;
    let logins = logins.iter().filter(|line| line.contains("LOGIN"));
    assert_eq!(logins.count(), 2);
    Ok(())
}

#[test]
fn a_connection_lost_while_idle_asks_for_a_new_list() -> TestResult {
    let reactions = with(vec![Reaction::HangUp("IDLE")], inbox(3));
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    assert_eq!(server.connect()?.idle(LONG_WAIT)?, IdleOutcome::NewMail);
    Ok(())
}
