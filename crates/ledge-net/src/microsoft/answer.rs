//! What the answers of Microsoft mean.

use std::time::Duration;

use serde::Deserialize;
use ureq::http::StatusCode;

use super::Failure;
use crate::{Error, PlainText, Result, Secret, url::parse_uri};

/// The protocol gives this one when the answer has none.
const USUAL_INTERVAL: u64 = 5;
const SHORTEST_INTERVAL: Duration = Duration::from_secs(1);
const LONGEST_INTERVAL: Duration = Duration::from_mins(1);
const LONGEST_CODE_LIFE: Duration = Duration::from_hours(1);
const LONGEST_TOKEN_LIFE: Duration = Duration::from_hours(24);
/// Personal accounts are sent to `microsoft.com` or `live.com`, the others to `microsoftonline.com`.
const MICROSOFT_DOMAINS: [&str; 3] = ["microsoft.com", "live.com", "microsoftonline.com"];

/// A sign-in that waits for the user.
#[derive(Debug, Clone)]
pub struct DeviceCode {
    pub prompt: Prompt,
    pub(super) device: Secret,
    pub(super) interval: Duration,
    pub(super) life: Duration,
}

/// What the user has to do: type the code in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    code: PlainText,
    page: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: Secret,
    pub refresh: Option<Secret>,
    pub expires_in: Duration,
}

/// The answer to a request, when it does not end the sign-in.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Granted(Vec<u8>),
    /// The user did not finish yet.
    Pending,
    SlowDown,
}

#[derive(Deserialize)]
struct CodeAnswer {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

impl Prompt {
    /// Refuses a page outside Microsoft: the user signs in there.
    fn new(code: &str, page: String) -> Result<Self> {
        let code = PlainText::line(code);
        if code.is_empty() || !is_microsoft_page(&page)? {
            return Err(Error::Protocol("the Microsoft sign-in page is not valid"));
        }
        Ok(Self { code, page })
    }

    #[must_use]
    pub fn code(&self) -> &str {
        self.code.as_str()
    }

    /// An `https` address of Microsoft.
    #[must_use]
    pub fn page(&self) -> &str {
        &self.page
    }
}

fn is_microsoft_page(page: &str) -> Result<bool> {
    let uri = parse_uri(page)?;
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    // A user name or a port in the address is never expected.
    let is_plain = uri
        .authority()
        .is_some_and(|authority| authority.as_str().eq_ignore_ascii_case(&host));
    let is_microsoft = MICROSOFT_DOMAINS.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|start| start.is_empty() || start.ends_with('.'))
    });
    Ok(uri.scheme_str() == Some("https") && is_plain && is_microsoft)
}

pub(super) fn read_code(content: &[u8]) -> Result<DeviceCode> {
    let answer: CodeAnswer = serde_json::from_slice(content)
        .map_err(|_| Error::Protocol("the Microsoft code is not valid JSON"))?;
    let interval = Duration::from_secs(answer.interval.unwrap_or(USUAL_INTERVAL));
    Ok(DeviceCode {
        prompt: Prompt::new(&answer.user_code, answer.verification_uri)?,
        device: Secret::new(answer.device_code),
        interval: interval.clamp(SHORTEST_INTERVAL, LONGEST_INTERVAL),
        life: Duration::from_secs(answer.expires_in).min(LONGEST_CODE_LIFE),
    })
}

pub(super) fn read_tokens(content: &[u8]) -> Result<Tokens> {
    let answer: TokenAnswer = serde_json::from_slice(content)
        .map_err(|_| Error::Protocol("the Microsoft tokens are not valid JSON"))?;
    Ok(Tokens {
        access: Secret::new(answer.access_token),
        refresh: answer.refresh_token.map(Secret::new),
        expires_in: Duration::from_secs(answer.expires_in).min(LONGEST_TOKEN_LIFE),
    })
}

pub(super) fn read_reply(status: StatusCode, content: Vec<u8>) -> Result<Reply> {
    if status.is_success() {
        return Ok(Reply::Granted(content));
    }
    let refusal: Option<Refusal> = serde_json::from_slice(&content).ok();
    match refusal.as_ref().map(|refusal| refusal.error.as_str()) {
        Some("authorization_pending") => Ok(Reply::Pending),
        Some("slow_down") => Ok(Reply::SlowDown),
        error => Err(error
            .and_then(failure)
            .map_or(Error::Status(status), Error::Microsoft)),
    }
}

/// `None` for an error that says nothing about the user or the application.
fn failure(error: &str) -> Option<Failure> {
    match error {
        "authorization_declined" | "access_denied" => Some(Failure::Declined),
        "expired_token" | "code_expired" | "bad_verification_code" => Some(Failure::CodeExpired),
        "invalid_grant" | "interaction_required" | "login_required" | "consent_required" => {
            Some(Failure::AccessEnded)
        }
        "invalid_client" | "unauthorized_client" | "invalid_request" | "invalid_scope" => {
            Some(Failure::ApplicationRefused)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::TestResult;

    const CODE: &str = r#"{"device_code":"d","user_code":" AB12 ","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":7,"message":"m"}"#;

    fn refused(status: StatusCode, error: &str) -> Result<Reply> {
        let content = format!(r#"{{"error":"{error}","error_description":"AADSTS0"}}"#);
        read_reply(status, content.into_bytes())
    }

    #[test]
    fn a_code_is_read_with_its_page_and_times() -> TestResult {
        let code = read_code(CODE.as_bytes())?;
        assert_eq!(code.prompt.code(), "AB12");
        assert_eq!(code.prompt.page(), "https://www.microsoft.com/link");
        assert_eq!(code.device, Secret::new("d"));
        assert_eq!(code.interval, Duration::from_secs(7));
        assert_eq!(code.life, Duration::from_mins(15));
        Ok(())
    }

    #[test]
    fn the_times_of_a_code_stay_within_limits() -> TestResult {
        let without = read_code(CODE.replace(r#","interval":7"#, "").as_bytes())?;
        assert_eq!(without.interval, Duration::from_secs(USUAL_INTERVAL));
        let eager = CODE.replace(":7,", ":0,").replace("900", "99999999");
        let eager = read_code(eager.as_bytes())?;
        assert_eq!(eager.interval, SHORTEST_INTERVAL);
        assert_eq!(eager.life, LONGEST_CODE_LIFE);
        Ok(())
    }

    #[test]
    fn only_a_microsoft_page_is_accepted() {
        for page in [
            "https://microsoft.com/devicelogin",
            "https://www.microsoft.com/link",
            "https://login.live.com/oauth20_remoteconnect.srf",
            "https://login.microsoftonline.com/common/oauth2/deviceauth",
        ] {
            assert!(Prompt::new("A", page.to_owned()).is_ok(), "{page}");
        }
        for page in [
            "http://microsoft.com/link",
            "https://evilmicrosoft.com/link",
            "https://microsoft.com.example.com/link",
            "https://microsoft.com@example.com/link",
            "https://example.com@microsoft.com/link",
            "https://microsoft.com:8443/link",
            "ms-settings:about",
            "",
        ] {
            assert!(Prompt::new("A", page.to_owned()).is_err(), "{page}");
        }
    }

    #[test]
    fn a_code_that_lacks_something_is_refused() {
        for content in ["", "{}", "[]", &CODE.replace(" AB12 ", " ")] {
            assert!(read_code(content.as_bytes()).is_err(), "{content}");
        }
    }

    #[test]
    fn tokens_are_read_with_or_without_a_new_refresh_token() -> TestResult {
        let both = read_tokens(br#"{"access_token":"a","refresh_token":"r","expires_in":3599}"#)?;
        assert_eq!(both.access, Secret::new("a"));
        assert_eq!(both.refresh, Some(Secret::new("r")));
        assert_eq!(both.expires_in, Duration::from_secs(3599));
        let one = read_tokens(br#"{"access_token":"a","expires_in":18446744073709551615}"#)?;
        assert_eq!(one.refresh, None);
        assert_eq!(one.expires_in, LONGEST_TOKEN_LIFE);
        assert!(read_tokens(b"{}").is_err());
        Ok(())
    }

    #[test]
    fn a_waiting_sign_in_goes_on() -> TestResult {
        let status = StatusCode::BAD_REQUEST;
        let pending = refused(status, "authorization_pending")?;
        assert_eq!(pending, Reply::Pending);
        assert_eq!(refused(status, "slow_down")?, Reply::SlowDown);
        let granted = read_reply(StatusCode::OK, b"x".to_vec())?;
        assert_eq!(granted, Reply::Granted(b"x".to_vec()));
        Ok(())
    }

    #[test]
    fn every_refusal_has_its_reason() {
        for (error, expected) in [
            ("authorization_declined", Failure::Declined),
            ("access_denied", Failure::Declined),
            ("expired_token", Failure::CodeExpired),
            ("bad_verification_code", Failure::CodeExpired),
            ("invalid_grant", Failure::AccessEnded),
            ("invalid_client", Failure::ApplicationRefused),
            ("unauthorized_client", Failure::ApplicationRefused),
        ] {
            let result = refused(StatusCode::BAD_REQUEST, error);
            assert!(
                matches!(result, Err(Error::Microsoft(found)) if found == expected),
                "{error}"
            );
        }
    }

    #[test]
    fn an_unknown_error_keeps_the_status() {
        let busy = StatusCode::SERVICE_UNAVAILABLE;
        let unnamed = read_reply(busy, b"<html>".to_vec());
        for result in [refused(busy, "temporarily_unavailable"), unnamed] {
            assert!(matches!(result, Err(Error::Status(status)) if status == busy));
        }
    }
}
