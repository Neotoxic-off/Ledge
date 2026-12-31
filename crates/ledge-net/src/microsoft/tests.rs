//! Whole sign-ins with a fake Microsoft.

use std::sync::{Arc, mpsc::channel};

use super::{Access, ApplicationId, Failure, OAuth};
use crate::{
    Error, Secret, SecureUrl,
    test_http::{FakeHttp, TestResult, answer},
};

const ID: &str = "00001111-aaaa-2222-bbbb-3333cccc4444";
const CODE: &str = r#"{"device_code":"d&d","user_code":"AB12","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":1}"#;
const SCOPE: &str = "scope=https%3A%2F%2Foutlook.office.com%2FIMAP.AccessAsUser.All";

fn client(server: &FakeHttp) -> TestResult<OAuth> {
    let service = SecureUrl::parse(&server.base_url)?;
    Ok(OAuth::new(service, ApplicationId::parse(ID)?))
}

fn tokens(access: &str, refresh: &str, expires_in: u32) -> String {
    let body = format!(
        r#"{{"access_token":"{access}","refresh_token":"{refresh}","expires_in":{expires_in}}}"#
    );
    answer("200 OK", "", &body)
}

fn refusal(error: &str) -> String {
    let body = format!(r#"{{"error":"{error}"}}"#);
    answer("400 Bad Request", "", &body)
}

#[test]
fn a_sign_in_asks_until_the_user_has_finished() -> TestResult {
    let server = FakeHttp::start(vec![
        answer("200 OK", "", CODE),
        refusal("authorization_pending"),
        tokens("a", "r", 3599),
    ])?;
    let oauth = client(&server)?;
    let code = oauth.ask_code()?;
    assert_eq!(code.prompt.code(), "AB12");
    let (_life, stop) = channel();
    let tokens = oauth.wait(&code, &stop)?;
    assert_eq!(tokens.refresh, Some(Secret::new("r")));
    let requests = server.requests()?;
    assert!(requests[0].starts_with("POST /consumers/oauth2/v2.0/devicecode "));
    assert!(requests[0].contains(&format!("client_id={ID}&{SCOPE}")));
    let form =
        "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code&device_code=d%26d";
    for request in &requests[1..] {
        assert!(request.starts_with("POST /consumers/oauth2/v2.0/token "));
        assert!(request.ends_with(form), "{request}");
        assert!(!request.contains("client_secret"));
    }
    Ok(())
}

#[test]
fn a_refused_or_expired_sign_in_stops() -> TestResult {
    for (error, expected) in [
        ("authorization_declined", Failure::Declined),
        ("expired_token", Failure::CodeExpired),
    ] {
        let server = FakeHttp::start(vec![answer("200 OK", "", CODE), refusal(error)])?;
        let oauth = client(&server)?;
        let (_life, stop) = channel();
        let result = oauth.wait(&oauth.ask_code()?, &stop);
        assert!(matches!(result, Err(Error::Microsoft(found)) if found == expected));
    }
    Ok(())
}

#[test]
fn a_cancelled_sign_in_asks_nothing_more() -> TestResult {
    let server = FakeHttp::start(vec![answer("200 OK", "", CODE)])?;
    let oauth = client(&server)?;
    let code = oauth.ask_code()?;
    let (life, stop) = channel();
    drop(life);
    assert!(matches!(oauth.wait(&code, &stop), Err(Error::Cancelled)));
    assert_eq!(server.requests()?.len(), 1);
    Ok(())
}

#[test]
fn a_code_without_time_left_has_expired() -> TestResult {
    let expired = CODE.replace("900", "0");
    let server = FakeHttp::start(vec![answer("200 OK", "", &expired)])?;
    let oauth = client(&server)?;
    let (_life, stop) = channel();
    let result = oauth.wait(&oauth.ask_code()?, &stop);
    let expected = Failure::CodeExpired;
    assert!(matches!(result, Err(Error::Microsoft(found)) if found == expected));
    Ok(())
}

#[test]
fn a_refused_application_gives_no_code() -> TestResult {
    let server = FakeHttp::start(vec![refusal("unauthorized_client")])?;
    let result = client(&server)?.ask_code();
    let expected = Failure::ApplicationRefused;
    assert!(matches!(result, Err(Error::Microsoft(found)) if found == expected));
    Ok(())
}

#[test]
fn a_token_is_reused_until_it_is_about_to_expire() -> TestResult {
    let server = FakeHttp::start(vec![
        tokens("first", "r1", 60),
        tokens("second", "r2", 3599),
        refusal("invalid_grant"),
    ])?;
    let (kept, changes) = channel();
    let keep = Box::new(move |old: &Secret, new: &Secret| {
        if kept.send((old.clone(), new.clone())).is_err() {
            eprintln!("the test has ended");
        }
    });
    let access = Arc::new(Access::new(client(&server)?, Secret::new("r0"), keep));
    assert_eq!(access.token()?, Secret::new("first"));
    assert_eq!(access.token()?, Secret::new("second"));
    assert_eq!(access.token()?, Secret::new("second"));
    access.forget_token();
    let ended = access.token();
    let expected = Failure::AccessEnded;
    assert!(matches!(ended, Err(Error::Microsoft(found)) if found == expected));
    assert_eq!(access.refresh_token(), Secret::new("r2"));
    let changes: Vec<(Secret, Secret)> = changes.try_iter().collect();
    let secret = Secret::new;
    assert_eq!(
        changes,
        [(secret("r0"), secret("r1")), (secret("r1"), secret("r2"))]
    );
    let requests = server.requests()?;
    assert!(requests[1].contains("grant_type=refresh_token&refresh_token=r1&scope="));
    Ok(())
}
