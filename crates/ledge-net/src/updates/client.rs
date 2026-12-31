//! Asks GitHub for the latest release.

use std::time::Duration;

use ureq::{
    Agent, Body, RequestBuilder,
    http::{Response, StatusCode, Uri},
    typestate::WithoutBody,
};

use super::{
    release::{Answer, Release},
    repository::Repository,
    version::Version,
};
use crate::{Bytes, Error, PlainText, Result, Retry, Secret, SecureUrl, UnixTime, http};

pub const GITHUB_API_URL: &str = "https://api.github.com";

const USER_AGENT: &str = "ledge-updater";
const MAX_ANSWER: Bytes = Bytes(1024 * 1024);
const JSON: &str = "application/vnd.github+json";
const RAW: &str = "application/vnd.github.raw+json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate,
    /// Always newer than the running version.
    Available(Release),
}

/// Follows the releases of one repository. Keep it between checks: unchanged answers cost no request quota.
pub struct UpdateClient {
    pub(super) agent: Agent,
    pub(super) service: SecureUrl,
    pub(super) repository: Repository,
    pub(super) is_trusted_redirect: fn(&Uri) -> bool,
    token: Option<Secret>,
    running: Version,
    previous: Option<Check>,
}

struct Check {
    etag: String,
    status: UpdateStatus,
}

impl UpdateClient {
    /// `service` is normally [`GITHUB_API_URL`].
    #[must_use]
    pub fn new(service: SecureUrl, repository: Repository, running: Version) -> Self {
        Self {
            agent: http::internet_agent(),
            service,
            repository,
            is_trusted_redirect: is_github_file_host,
            token: None,
            running,
            previous: None,
        }
    }

    /// Needed for a private repository. The token goes to the API host only.
    #[must_use]
    pub fn with_token(mut self, token: Secret) -> Self {
        self.token = Some(token);
        self
    }

    /// Compares the latest release with the running version.
    ///
    /// # Errors
    /// [`Error::RepositoryAccessNeeded`], [`Error::LoginRefused`] when the token is refused, [`Error::RateLimited`], or
    /// when the request fails or the answer is malformed.
    pub fn check(&mut self) -> Result<UpdateStatus> {
        let path = format!("{}/releases/latest", self.repository.path());
        let mut request = self.api_request(&path, JSON);
        if let Some(previous) = &self.previous {
            request = request.header("If-None-Match", &previous.etag);
        }
        let response = request.call()?;
        if let Some(previous) = &self.previous
            && response.status() == StatusCode::NOT_MODIFIED
        {
            return Ok(previous.status.clone());
        }
        let response = accept(response)?;
        let etag = http::header(&response, "ETag").map(str::to_owned);
        let status = self.compare(response)?;
        self.previous = etag.map(|etag| Check {
            etag,
            status: status.clone(),
        });
        Ok(status)
    }

    fn compare(&self, response: Response<Body>) -> Result<UpdateStatus> {
        let content = http::read_success(response, MAX_ANSWER)?;
        let answer: Answer = serde_json::from_slice(&content)
            .map_err(|_| Error::Protocol("the release is not valid JSON"))?;
        let newer = answer
            .into_release()?
            .filter(|release| release.version > self.running);
        Ok(newer.map_or(UpdateStatus::UpToDate, UpdateStatus::Available))
    }

    /// Reads a small file of the repository, from its main branch.
    ///
    /// # Errors
    /// The same as for [`UpdateClient::check`].
    pub fn read_file(&self, path: &str) -> Result<Vec<u8>> {
        let path = format!("{}/contents/{path}", self.repository.path());
        let response = accept(self.api_request(&path, RAW).call()?)?;
        http::read_success(response, MAX_ANSWER)
    }

    /// A request to the API host, the only one that may carry the token.
    pub(super) fn api_request(&self, path: &str, accept: &str) -> RequestBuilder<WithoutBody> {
        let request = self
            .anonymous_request(&self.service.join(path))
            .header("Accept", accept);
        match &self.token {
            Some(token) => request.header("Authorization", format!("Bearer {}", token.expose())),
            None => request,
        }
    }

    pub(super) fn anonymous_request(&self, url: &str) -> RequestBuilder<WithoutBody> {
        self.agent.get(url).header("User-Agent", USER_AGENT)
    }
}

/// Gives the refusals of the GitHub API their own errors.
pub(super) fn accept(response: Response<Body>) -> Result<Response<Body>> {
    match response.status() {
        StatusCode::UNAUTHORIZED => {
            let reason = "GitHub refused the access token";
            Err(Error::LoginRefused(PlainText::line(reason)))
        }
        StatusCode::NOT_FOUND => Err(Error::RepositoryAccessNeeded),
        StatusCode::TOO_MANY_REQUESTS => Err(Error::RateLimited(retry(&response))),
        StatusCode::FORBIDDEN if is_rate_limited(&response) => {
            Err(Error::RateLimited(retry(&response)))
        }
        _ => Ok(response),
    }
}

/// GitHub also answers 403 for other reasons.
fn is_rate_limited(response: &Response<Body>) -> bool {
    http::header(response, "X-RateLimit-Remaining") == Some("0")
        || http::header(response, "Retry-After").is_some()
}

fn retry(response: &Response<Body>) -> Retry {
    let number = |name: &str| http::header(response, name)?.parse::<u32>().ok();
    if let Some(seconds) = number("Retry-After") {
        Retry::After(Duration::from_secs(seconds.into()))
    } else if let Some(time) = number("X-RateLimit-Reset") {
        Retry::At(UnixTime(time.into()))
    } else {
        Retry::Unknown
    }
}

/// GitHub keeps release files on several hosts of these domains.
fn is_github_file_host(url: &Uri) -> bool {
    let host = url.host().unwrap_or_default().to_ascii_lowercase();
    let is_github = host == "github.com" || host.ends_with(".githubusercontent.com");
    url.scheme_str() == Some("https") && is_github
}

#[cfg(test)]
mod tests {
    use super::is_github_file_host;
    use crate::{test_http::TestResult, url::parse_uri};

    #[test]
    fn only_secure_github_hosts_are_trusted() -> TestResult {
        for (url, is_trusted) in [
            ("https://release-assets.githubusercontent.com/a?b=c", true),
            ("https://github.com/a", true),
            ("http://github.com/a", false),
            ("https://githubusercontent.com.example.com/a", false),
            ("https://evilgithubusercontent.com/a", false),
            ("https://github.com@example.com/a", false),
            ("/a", false),
        ] {
            assert_eq!(is_github_file_host(&parse_uri(url)?), is_trusted, "{url}");
        }
        Ok(())
    }
}
