//! A Microsoft mailbox, with a fake Microsoft and the fake IMAP server.

use std::sync::Arc;

use super::{
    MessageCount, PageRequest, SignIn,
    fake_server::{Certificate, FakeServer, Reaction},
};
use crate::{
    Error, Secret, SecureUrl, UserName, base64,
    microsoft::{Access, ApplicationId, Failure, OAuth},
    test_http::{FakeHttp, TestResult, answer},
};

const FIRST: PageRequest = PageRequest {
    skip: MessageCount(0),
    count: MessageCount(0),
};

fn sign_in(microsoft: &FakeHttp) -> TestResult<SignIn> {
    let application = ApplicationId::parse("00001111-aaaa-2222-bbbb-3333cccc4444")?;
    let oauth = OAuth::new(SecureUrl::parse(&microsoft.base_url)?, application);
    let access = Access::new(oauth, Secret::new("r"), Box::new(|_, _| {}));
    let user = UserName::new("me@outlook.com");
    Ok(SignIn::Microsoft(user, Arc::new(access)))
}

fn token(name: &str) -> String {
    let body = format!(r#"{{"access_token":"{name}","expires_in":3599}}"#);
    answer("200 OK", "", &body)
}

fn proof(token: &str) -> String {
    let fields = format!("user=me@outlook.com\x01auth=Bearer {token}\x01\x01");
    format!("AUTHENTICATE XOAUTH2 {}", base64::encode(fields.as_bytes()))
}

#[test]
fn a_lost_connection_signs_in_again_with_the_same_token() -> TestResult {
    let microsoft = FakeHttp::start(vec![token("one")])?;
    let selected = "* 3 EXISTS\r\n* OK [UIDVALIDITY 7] valid\r\n";
    let reactions = vec![
        Reaction::HangUp("NOOP"),
        Reaction::Answer("SELECT INBOX", selected.into()),
    ];
    let server = FakeServer::start(Certificate::Valid, reactions)?;
    let mut mailbox = server.connect_with(sign_in(&microsoft)?)?;
    assert_eq!(mailbox.list(FIRST)?.total, MessageCount(3));
    drop(mailbox);
    let received = server.received()?;
    let expected = format!("L1 {}", proof("one"));
    let proofs = received.iter().filter(|line| **line == expected);
    assert_eq!(proofs.count(), 2);
    assert_eq!(microsoft.requests()?.len(), 1);
    Ok(())
}

#[test]
fn a_refused_token_gets_an_empty_answer_and_is_forgotten() -> TestResult {
    let microsoft = FakeHttp::start(vec![token("one"), token("two")])?;
    let sign_in = sign_in(&microsoft)?;
    for name in ["one", "two"] {
        let reactions = vec![Reaction::Challenge("AUTHENTICATE")];
        let server = FakeServer::start(Certificate::Valid, reactions)?;
        let result = server.connect_with(sign_in.clone());
        let expected = Failure::MailboxRefused;
        assert!(matches!(result, Err(Error::Microsoft(found)) if found == expected));
        let lines = [format!("L1 {}", proof(name)), String::new()];
        assert_eq!(server.received()?, lines);
    }
    Ok(())
}

#[test]
fn a_bad_certificate_gets_no_byte_of_the_token() -> TestResult {
    let microsoft = FakeHttp::start(vec![token("one")])?;
    let server = FakeServer::start(Certificate::SelfSigned, Vec::new())?;
    let result = server.connect_with(sign_in(&microsoft)?);
    assert!(matches!(result, Err(Error::Tls(_))));
    assert_eq!(server.received()?, Vec::<String>::new());
    Ok(())
}
