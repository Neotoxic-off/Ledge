//! Token requests for the user's own Discord application.

use std::time::Duration;

use serde::Deserialize;
use ureq::{Agent, http::StatusCode};

use super::id::ClientId;
use crate::{Bytes, Error, PlainText, Result, Secret, SecureUrl, http};

pub const DISCORD_URL: &str = "https://discord.com";
/// The user registers this address in the `OAuth2` page of the application. Nothing listens on it.
pub const REDIRECT_URI: &str = "http://localhost";

const MAX_ANSWER: Bytes = Bytes(64 * 1024);

/// Comes from [`super::Discord::authorize`] and works once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationCode(Secret);

impl AuthorizationCode {
    pub(super) fn new(code: &str) -> Self {
        Self(Secret::new(code))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: Secret,
    pub refresh: Secret,
    pub expires_in: Duration,
}

#[derive(Deserialize)]
struct Answer {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

pub struct OAuth {
    agent: Agent,
    service: SecureUrl,
    client_id: ClientId,
    client_secret: Secret,
}

impl OAuth {
    /// `service` is normally [`DISCORD_URL`].
    #[must_use]
    pub fn new(service: SecureUrl, client_id: ClientId, client_secret: Secret) -> Self {
        Self {
            agent: http::internet_agent(),
            service,
            client_id,
            client_secret,
        }
    }

    /// # Errors
    /// When the request fails or Discord refuses the code.
    pub fn exchange(&self, code: &AuthorizationCode) -> Result<Tokens> {
        self.request(&[
            ("grant_type", "authorization_code"),
            ("code", code.0.expose()),
            ("redirect_uri", REDIRECT_URI),
        ])
    }

    /// Replaces both tokens. The old refresh token stops working, so store the new one.
    ///
    /// # Errors
    /// When the request fails, or with [`Error::LoginRefused`] when the user must authorize again.
    pub fn refresh(&self, refresh_token: &Secret) -> Result<Tokens> {
        self.request(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.expose()),
        ])
    }

    fn request(&self, grant: &[(&str, &str)]) -> Result<Tokens> {
        let application = [
            ("client_id", self.client_id.as_str()),
            ("client_secret", self.client_secret.expose()),
        ];
        let response = self
            .agent
            .post(self.service.join("/api/oauth2/token"))
            .send_form(application.iter().chain(grant).copied())?;
        if [StatusCode::BAD_REQUEST, StatusCode::UNAUTHORIZED].contains(&response.status()) {
            let reason = "Discord refused the application or its authorization";
            return Err(Error::LoginRefused(PlainText::line(reason)));
        }
        let content = http::read_success(response, MAX_ANSWER)?;
        let answer: Answer = serde_json::from_slice(&content)
            .map_err(|_| Error::Protocol("the Discord tokens are not valid JSON"))?;
        Ok(Tokens {
            access: Secret::new(answer.access_token),
            refresh: Secret::new(answer.refresh_token),
            expires_in: Duration::from_secs(answer.expires_in),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{AuthorizationCode, OAuth};
    use crate::{
        Error, Secret, SecureUrl,
        discord::ClientId,
        test_http::{FakeHttp, TestResult, answer},
    };

    const TOKENS: &str = r#"{"access_token":"a","refresh_token":"r","expires_in":604800}"#;

    fn client(server: &FakeHttp) -> TestResult<OAuth> {
        let service = SecureUrl::parse(&server.base_url)?;
        let secret = Secret::new("s&t");
        Ok(OAuth::new(service, ClientId::parse("123")?, secret))
    }

    #[test]
    fn exchange_sends_the_code_and_returns_tokens() -> TestResult {
        let server = FakeHttp::start(vec![answer("200 OK", "", TOKENS)])?;
        let tokens = client(&server)?.exchange(&AuthorizationCode::new("the-code"))?;
        assert_eq!(tokens.access, Secret::new("a"));
        assert_eq!(tokens.expires_in, Duration::from_hours(168));
        let requests = server.requests()?;
        assert!(requests[0].starts_with("POST /api/oauth2/token "));
        let form = "client_id=123&client_secret=s%26t&grant_type=authorization_code&code=the-code\
                    &redirect_uri=http%3A%2F%2Flocalhost";
        assert!(requests[0].ends_with(form), "{}", requests[0]);
        Ok(())
    }

    #[test]
    fn refresh_returns_tokens_or_asks_to_authorize_again() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("200 OK", "", TOKENS),
            answer("400 Bad Request", "", r#"{"error":"invalid_grant"}"#),
        ])?;
        let oauth = client(&server)?;
        let old = Secret::new("old");
        assert_eq!(oauth.refresh(&old)?.refresh, Secret::new("r"));
        assert!(matches!(oauth.refresh(&old), Err(Error::LoginRefused(_))));
        let requests = server.requests()?;
        assert!(requests[0].ends_with("grant_type=refresh_token&refresh_token=old"));
        Ok(())
    }
}
